use crate::graph::error::GraphError;
use crate::graph::keys::{app_key, app_version_key, dependency_key, normalize_ident};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const DEFAULT_ECOSYSTEM: &str = "crates.io";

#[derive(Debug, Clone, Deserialize, Serialize, schemars::JsonSchema)]
pub struct DependencyInput {
    /// Name of the crate, library, or internal service dependency.
    pub name: String,
    /// Exact version string (e.g., "0.8.9", "1.0.0").
    pub version: String,
    /// Ecosystem qualifier (defaults to request ecosystem or "crates.io").
    pub ecosystem: Option<String>,
    /// Dependency scope: runtime | build | dev | optional.
    pub dependency_scope: Option<String>,
    /// Optional version constraint requirement (e.g., "^0.8").
    pub version_req: Option<String>,
    /// Optional structured metadata for this dependency edge.
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AppRegisterDependenciesRequest {
    pub app_name: String,
    pub app_version: String,
    pub dependencies: Vec<DependencyInput>,
    /// Default ecosystem applied to dependencies that omit `ecosystem` (defaults to "crates.io").
    pub ecosystem: Option<String>,
    /// When true, removes previously declared DEPENDS_ON edges not present in `dependencies`.
    pub replace_existing: Option<bool>,
    /// Optional structured metadata on the application version node.
    pub metadata: Option<Value>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AppRegisterDependenciesResult {
    pub app_key: String,
    pub app_version_key: String,
    pub dependencies_upserted: usize,
    pub edges_created: usize,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DependencyRegisterTransitiveRequest {
    pub name: String,
    pub version: String,
    pub dependencies: Vec<DependencyInput>,
    pub ecosystem: Option<String>,
    pub replace_existing: Option<bool>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct DependencyRegisterTransitiveResult {
    pub dependency_key: String,
    pub dependencies_upserted: usize,
    pub edges_created: usize,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AppBrowseRequest {
    pub q: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AppSummary {
    pub canonical_key: String,
    pub name: String,
    pub versions: Vec<AppVersionSummary>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AppVersionSummary {
    pub canonical_key: String,
    pub version: String,
    pub metadata: Value,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AppGetDependenciesRequest {
    pub app_name: String,
    pub app_version: String,
    pub include_transitive: Option<bool>,
    pub max_depth: Option<u8>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ResolvedDependency {
    pub canonical_key: String,
    pub ecosystem: Option<String>,
    pub name: String,
    pub version: Option<String>,
    pub dependency_scope: Option<String>,
    pub hop_depth: i32,
    pub is_direct: bool,
    pub path: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AppDependenciesResult {
    pub app_name: String,
    pub app_version: String,
    pub app_version_key: String,
    pub dependencies: Vec<ResolvedDependency>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct FindCommonDependenciesRequest {
    pub app_names: Option<Vec<String>>,
    pub ecosystem: Option<String>,
    pub include_transitive: Option<bool>,
    pub min_shared_count: Option<usize>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct DependencyUsage {
    pub app_name: String,
    pub app_version: String,
    pub dependency_version: String,
    pub hop_depth: i32,
    pub path: Vec<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SharedDependencyGroup {
    pub ecosystem: String,
    pub dependency_name: String,
    pub shared_by_count: usize,
    pub versions_used: Vec<String>,
    pub has_version_fragmentation: bool,
    pub usages: Vec<DependencyUsage>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct FindCommonDependenciesResult {
    pub apps_evaluated: Vec<String>,
    pub shared_dependencies: Vec<SharedDependencyGroup>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct AppDeleteRequest {
    pub app_name: String,
    pub app_version: Option<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AppDeleteResult {
    pub deleted_keys: Vec<String>,
}

fn validate_dependency_scope(scope: Option<&str>) -> Result<Option<String>, GraphError> {
    match scope {
        None => Ok(None),
        Some(raw) => {
            let norm = raw.trim().to_lowercase();
            match norm.as_str() {
                "runtime" | "build" | "dev" | "optional" => Ok(Some(norm)),
                _ => Err(GraphError::InvalidDependencyScope(raw.to_string())),
            }
        }
    }
}

pub async fn register_application_dependencies(
    pool: &PgPool,
    req: AppRegisterDependenciesRequest,
) -> Result<AppRegisterDependenciesResult, GraphError> {
    let app_canonical = app_key(&req.app_name)?;
    let app_ver_canonical = app_version_key(&req.app_name, &req.app_version)?;
    let app_name_norm = normalize_ident(&req.app_name, "app_name")?;
    let app_ver_trimmed = req.app_version.trim().to_string();
    let default_eco = match req.ecosystem.as_deref() {
        Some(eco) => normalize_ident(eco, "ecosystem")?,
        None => DEFAULT_ECOSYSTEM.to_string(),
    };
    let app_ver_meta = req.metadata.unwrap_or_else(|| json!({}));

    let mut tx = pool.begin().await?;

    let app_id: Uuid = sqlx::query_scalar(
        "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name) \
         VALUES ($1, 'software', 'application', $2) \
         ON CONFLICT (canonical_key) DO UPDATE SET name = EXCLUDED.name, updated_at = NOW() \
         RETURNING id",
    )
    .bind(&app_canonical)
    .bind(&app_name_norm)
    .fetch_one(&mut *tx)
    .await?;

    let app_ver_id: Uuid = sqlx::query_scalar(
        "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, version, metadata) \
         VALUES ($1, 'software', 'app_version', $2, $3, $4) \
         ON CONFLICT (canonical_key) DO UPDATE \
         SET metadata = graph_nodes.metadata || EXCLUDED.metadata, updated_at = NOW() \
         RETURNING id",
    )
    .bind(&app_ver_canonical)
    .bind(&app_name_norm)
    .bind(&app_ver_trimmed)
    .bind(&app_ver_meta)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO graph_edges (source_id, target_id, relation, criticality) \
         VALUES ($1, $2, 'HAS_VERSION', 'required') \
         ON CONFLICT (source_id, target_id, relation) DO UPDATE SET updated_at = NOW()",
    )
    .bind(app_id)
    .bind(app_ver_id)
    .execute(&mut *tx)
    .await?;

    let mut dep_ids = Vec::with_capacity(req.dependencies.len());
    for dep in &req.dependencies {
        let eco = match dep.ecosystem.as_deref() {
            Some(e) => normalize_ident(e, "ecosystem")?,
            None => default_eco.clone(),
        };
        let dep_name_norm = normalize_ident(&dep.name, "dependency_name")?;
        let dep_canonical = dependency_key(&eco, &dep.name, &dep.version)?;
        let dep_ver = dep.version.trim().to_string();
        let scope = validate_dependency_scope(dep.dependency_scope.as_deref())?;

        let mut edge_meta = dep.metadata.clone().unwrap_or_else(|| json!({}));
        if let Some(ref vr) = dep.version_req
            && let Some(obj) = edge_meta.as_object_mut()
        {
            obj.insert("version_req".to_string(), json!(vr));
        }

        let dep_id: Uuid = sqlx::query_scalar(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, version, ecosystem) \
             VALUES ($1, 'software', 'dependency', $2, $3, $4) \
             ON CONFLICT (canonical_key) DO UPDATE SET updated_at = NOW() \
             RETURNING id",
        )
        .bind(&dep_canonical)
        .bind(&dep_name_norm)
        .bind(&dep_ver)
        .bind(&eco)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation, dependency_scope, criticality, metadata) \
             VALUES ($1, $2, 'DEPENDS_ON', $3, 'required', $4) \
             ON CONFLICT (source_id, target_id, relation) DO UPDATE \
             SET dependency_scope = COALESCE(EXCLUDED.dependency_scope, graph_edges.dependency_scope), \
                 metadata = graph_edges.metadata || EXCLUDED.metadata, \
                 updated_at = NOW()",
        )
        .bind(app_ver_id)
        .bind(dep_id)
        .bind(&scope)
        .bind(&edge_meta)
        .execute(&mut *tx)
        .await?;

        dep_ids.push(dep_id);
    }

    if req.replace_existing.unwrap_or(false) {
        if dep_ids.is_empty() {
            sqlx::query("DELETE FROM graph_edges WHERE source_id = $1 AND relation = 'DEPENDS_ON'")
                .bind(app_ver_id)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query(
                "DELETE FROM graph_edges \
                 WHERE source_id = $1 AND relation = 'DEPENDS_ON' AND NOT (target_id = ANY($2))",
            )
            .bind(app_ver_id)
            .bind(&dep_ids)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    Ok(AppRegisterDependenciesResult {
        app_key: app_canonical,
        app_version_key: app_ver_canonical,
        dependencies_upserted: dep_ids.len(),
        edges_created: dep_ids.len(),
    })
}

pub async fn register_dependency_dependencies(
    pool: &PgPool,
    req: DependencyRegisterTransitiveRequest,
) -> Result<DependencyRegisterTransitiveResult, GraphError> {
    let default_eco = match req.ecosystem.as_deref() {
        Some(eco) => normalize_ident(eco, "ecosystem")?,
        None => DEFAULT_ECOSYSTEM.to_string(),
    };
    let parent_name = normalize_ident(&req.name, "name")?;
    let parent_key = dependency_key(&default_eco, &req.name, &req.version)?;
    let parent_ver = req.version.trim().to_string();

    let mut tx = pool.begin().await?;

    let parent_id: Uuid = sqlx::query_scalar(
        "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, version, ecosystem) \
         VALUES ($1, 'software', 'dependency', $2, $3, $4) \
         ON CONFLICT (canonical_key) DO UPDATE SET updated_at = NOW() \
         RETURNING id",
    )
    .bind(&parent_key)
    .bind(&parent_name)
    .bind(&parent_ver)
    .bind(&default_eco)
    .fetch_one(&mut *tx)
    .await?;

    let mut child_ids = Vec::with_capacity(req.dependencies.len());
    for dep in &req.dependencies {
        let eco = match dep.ecosystem.as_deref() {
            Some(e) => normalize_ident(e, "ecosystem")?,
            None => default_eco.clone(),
        };
        let child_name = normalize_ident(&dep.name, "dependency_name")?;
        let child_key = dependency_key(&eco, &dep.name, &dep.version)?;
        let child_ver = dep.version.trim().to_string();
        let scope = validate_dependency_scope(dep.dependency_scope.as_deref())?;

        if child_key == parent_key {
            return Err(GraphError::SelfLoopNotAllowed(parent_key));
        }

        let mut edge_meta = dep.metadata.clone().unwrap_or_else(|| json!({}));
        if let Some(ref vr) = dep.version_req
            && let Some(obj) = edge_meta.as_object_mut()
        {
            obj.insert("version_req".to_string(), json!(vr));
        }

        let child_id: Uuid = sqlx::query_scalar(
            "INSERT INTO graph_nodes (canonical_key, layer, node_kind, name, version, ecosystem) \
             VALUES ($1, 'software', 'dependency', $2, $3, $4) \
             ON CONFLICT (canonical_key) DO UPDATE SET updated_at = NOW() \
             RETURNING id",
        )
        .bind(&child_key)
        .bind(&child_name)
        .bind(&child_ver)
        .bind(&eco)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO graph_edges (source_id, target_id, relation, dependency_scope, criticality, metadata) \
             VALUES ($1, $2, 'DEPENDS_ON', $3, 'required', $4) \
             ON CONFLICT (source_id, target_id, relation) DO UPDATE \
             SET dependency_scope = COALESCE(EXCLUDED.dependency_scope, graph_edges.dependency_scope), \
                 metadata = graph_edges.metadata || EXCLUDED.metadata, \
                 updated_at = NOW()",
        )
        .bind(parent_id)
        .bind(child_id)
        .bind(&scope)
        .bind(&edge_meta)
        .execute(&mut *tx)
        .await?;

        child_ids.push(child_id);
    }

    if req.replace_existing.unwrap_or(false) {
        if child_ids.is_empty() {
            sqlx::query("DELETE FROM graph_edges WHERE source_id = $1 AND relation = 'DEPENDS_ON'")
                .bind(parent_id)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query(
                "DELETE FROM graph_edges \
                 WHERE source_id = $1 AND relation = 'DEPENDS_ON' AND NOT (target_id = ANY($2))",
            )
            .bind(parent_id)
            .bind(&child_ids)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    Ok(DependencyRegisterTransitiveResult {
        dependency_key: parent_key,
        dependencies_upserted: child_ids.len(),
        edges_created: child_ids.len(),
    })
}

pub async fn list_applications(
    pool: &PgPool,
    req: AppBrowseRequest,
) -> Result<Vec<AppSummary>, GraphError> {
    let limit = req.limit.unwrap_or(50).min(500) as i64;
    let offset = req.offset.unwrap_or(0) as i64;
    let search = req
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s.to_lowercase()));

    let app_rows = sqlx::query(
        "SELECT id, canonical_key, name \
         FROM graph_nodes \
         WHERE layer = 'software' AND node_kind = 'application' \
           AND ($1::text IS NULL OR LOWER(name) LIKE $1 OR LOWER(canonical_key) LIKE $1) \
         ORDER BY name ASC \
         LIMIT $2 OFFSET $3",
    )
    .bind(&search)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let mut results = Vec::with_capacity(app_rows.len());
    for row in app_rows {
        let app_id: Uuid = row.get("id");
        let canonical_key: String = row.get("canonical_key");
        let name: String = row.get("name");

        let ver_rows = sqlx::query(
            "SELECT n.canonical_key, n.version, n.metadata \
             FROM graph_edges e \
             JOIN graph_nodes n ON n.id = e.target_id \
             WHERE e.source_id = $1 AND e.relation = 'HAS_VERSION' \
             ORDER BY n.version ASC",
        )
        .bind(app_id)
        .fetch_all(pool)
        .await?;

        let versions = ver_rows
            .into_iter()
            .map(|vr| AppVersionSummary {
                canonical_key: vr.get("canonical_key"),
                version: vr.get::<Option<String>, _>("version").unwrap_or_default(),
                metadata: vr.get("metadata"),
            })
            .collect();

        results.push(AppSummary {
            canonical_key,
            name,
            versions,
        });
    }

    Ok(results)
}

pub async fn get_application_dependencies(
    pool: &PgPool,
    req: AppGetDependenciesRequest,
) -> Result<AppDependenciesResult, GraphError> {
    let ver_key = app_version_key(&req.app_name, &req.app_version)?;
    let include_transitive = req.include_transitive.unwrap_or(true);
    let max_depth: i32 = if include_transitive {
        i32::from(req.max_depth.unwrap_or(10).max(1))
    } else {
        1
    };

    let start_row =
        sqlx::query("SELECT id, name, version FROM graph_nodes WHERE canonical_key = $1")
            .bind(&ver_key)
            .fetch_optional(pool)
            .await?;

    let Some(start) = start_row else {
        return Err(GraphError::NodeNotFound(ver_key));
    };
    let start_id: Uuid = start.get("id");
    let app_name: String = start.get("name");
    let app_version: String = start
        .get::<Option<String>, _>("version")
        .unwrap_or_else(|| req.app_version.trim().to_string());

    let rows = sqlx::query(
        "WITH RECURSIVE dep_tree AS ( \
            SELECT \
                e.target_id AS node_id, \
                n.canonical_key, \
                n.ecosystem, \
                n.name, \
                n.version, \
                e.dependency_scope, \
                1 AS depth, \
                ARRAY[$1::uuid, e.target_id] AS visited_ids, \
                ARRAY[$2::text, n.canonical_key] AS path_keys \
            FROM graph_edges e \
            JOIN graph_nodes n ON n.id = e.target_id \
            WHERE e.source_id = $1 AND e.relation = 'DEPENDS_ON' \
            UNION ALL \
            SELECT \
                e.target_id AS node_id, \
                n.canonical_key, \
                n.ecosystem, \
                n.name, \
                n.version, \
                e.dependency_scope, \
                dt.depth + 1 AS depth, \
                dt.visited_ids || e.target_id, \
                dt.path_keys || n.canonical_key \
            FROM dep_tree dt \
            JOIN graph_edges e ON e.source_id = dt.node_id AND e.relation = 'DEPENDS_ON' \
            JOIN graph_nodes n ON n.id = e.target_id \
            WHERE dt.depth < $3 AND NOT (e.target_id = ANY(dt.visited_ids)) \
        ) \
        SELECT DISTINCT ON (canonical_key) \
            canonical_key, ecosystem, name, version, dependency_scope, depth, path_keys \
        FROM dep_tree \
        ORDER BY canonical_key, depth ASC",
    )
    .bind(start_id)
    .bind(&ver_key)
    .bind(max_depth)
    .fetch_all(pool)
    .await?;

    let mut dependencies: Vec<ResolvedDependency> = rows
        .into_iter()
        .map(|r| {
            let depth: i32 = r.get("depth");
            ResolvedDependency {
                canonical_key: r.get("canonical_key"),
                ecosystem: r.get("ecosystem"),
                name: r.get("name"),
                version: r.get("version"),
                dependency_scope: r.get("dependency_scope"),
                hop_depth: depth,
                is_direct: depth == 1,
                path: r.get("path_keys"),
            }
        })
        .collect();
    dependencies.sort_by(|a, b| {
        a.hop_depth
            .cmp(&b.hop_depth)
            .then_with(|| a.canonical_key.cmp(&b.canonical_key))
    });

    Ok(AppDependenciesResult {
        app_name,
        app_version,
        app_version_key: ver_key,
        dependencies,
    })
}

pub async fn find_shared_dependencies(
    pool: &PgPool,
    req: FindCommonDependenciesRequest,
) -> Result<FindCommonDependenciesResult, GraphError> {
    let include_transitive = req.include_transitive.unwrap_or(true);
    let min_shared_count = req.min_shared_count.unwrap_or(2).max(1);
    let eco_filter = match req.ecosystem.as_deref() {
        Some(eco) => Some(normalize_ident(eco, "ecosystem")?),
        None => None,
    };

    // Resolve target application versions
    let app_ver_rows = if let Some(ref names) = req.app_names {
        let mut normalized = Vec::with_capacity(names.len());
        for n in names {
            normalized.push(normalize_ident(n, "app_name")?);
        }
        sqlx::query(
            "SELECT av.canonical_key, av.name, av.version \
             FROM graph_nodes av \
             WHERE av.layer = 'software' AND av.node_kind = 'app_version' \
               AND av.name = ANY($1) \
             ORDER BY av.name, av.version",
        )
        .bind(&normalized)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query(
            "SELECT av.canonical_key, av.name, av.version \
             FROM graph_nodes av \
             WHERE av.layer = 'software' AND av.node_kind = 'app_version' \
             ORDER BY av.name, av.version",
        )
        .fetch_all(pool)
        .await?
    };

    let mut apps_evaluated = BTreeSet::new();
    let mut grouped: BTreeMap<(String, String), Vec<DependencyUsage>> = BTreeMap::new();

    for row in app_ver_rows {
        let app_name: String = row.get("name");
        let app_ver: String = row.get::<Option<String>, _>("version").unwrap_or_default();
        apps_evaluated.insert(app_name.clone());

        let deps = get_application_dependencies(
            pool,
            AppGetDependenciesRequest {
                app_name: app_name.clone(),
                app_version: app_ver.clone(),
                include_transitive: Some(include_transitive),
                max_depth: Some(10),
            },
        )
        .await?;

        for d in deps.dependencies {
            let eco = d.ecosystem.unwrap_or_else(|| DEFAULT_ECOSYSTEM.to_string());
            if let Some(ref filter) = eco_filter
                && &eco != filter
            {
                continue;
            }
            grouped
                .entry((eco, d.name))
                .or_default()
                .push(DependencyUsage {
                    app_name: app_name.clone(),
                    app_version: app_ver.clone(),
                    dependency_version: d.version.unwrap_or_default(),
                    hop_depth: d.hop_depth,
                    path: d.path,
                });
        }
    }

    let mut shared_dependencies = Vec::new();
    for ((ecosystem, dependency_name), usages) in grouped {
        let distinct_apps: BTreeSet<&str> = usages.iter().map(|u| u.app_name.as_str()).collect();
        if distinct_apps.len() < min_shared_count {
            continue;
        }
        let versions_used: Vec<String> = usages
            .iter()
            .map(|u| u.dependency_version.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let has_version_fragmentation = versions_used.len() > 1;
        shared_dependencies.push(SharedDependencyGroup {
            ecosystem,
            dependency_name,
            shared_by_count: distinct_apps.len(),
            versions_used,
            has_version_fragmentation,
            usages,
        });
    }

    shared_dependencies.sort_by(|a, b| {
        b.shared_by_count
            .cmp(&a.shared_by_count)
            .then_with(|| a.dependency_name.cmp(&b.dependency_name))
    });

    Ok(FindCommonDependenciesResult {
        apps_evaluated: apps_evaluated.into_iter().collect(),
        shared_dependencies,
    })
}

pub async fn delete_application(
    pool: &PgPool,
    req: AppDeleteRequest,
) -> Result<AppDeleteResult, GraphError> {
    let mut tx = pool.begin().await?;
    let mut deleted_keys = Vec::new();

    if let Some(ref version) = req.app_version {
        let ver_key = app_version_key(&req.app_name, version)?;
        let deleted: Option<String> = sqlx::query_scalar(
            "DELETE FROM graph_nodes WHERE canonical_key = $1 RETURNING canonical_key",
        )
        .bind(&ver_key)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(k) = deleted else {
            return Err(GraphError::NodeNotFound(ver_key));
        };
        deleted_keys.push(k);
    } else {
        let a_key = app_key(&req.app_name)?;
        let app_id: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM graph_nodes WHERE canonical_key = $1")
                .bind(&a_key)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(id) = app_id else {
            return Err(GraphError::NodeNotFound(a_key));
        };

        let ver_keys: Vec<String> = sqlx::query_scalar(
            "DELETE FROM graph_nodes \
             WHERE id IN (SELECT target_id FROM graph_edges WHERE source_id = $1 AND relation = 'HAS_VERSION') \
             RETURNING canonical_key",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        deleted_keys.extend(ver_keys);

        sqlx::query("DELETE FROM graph_nodes WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        deleted_keys.push(a_key);
    }

    tx.commit().await?;
    Ok(AppDeleteResult { deleted_keys })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support;

    fn dep(name: &str, version: &str) -> DependencyInput {
        DependencyInput {
            name: name.to_string(),
            version: version.to_string(),
            ecosystem: None,
            dependency_scope: Some("runtime".to_string()),
            version_req: None,
            metadata: None,
        }
    }

    #[tokio::test]
    async fn test_dogfood_apps_idempotent_transitive_and_common_dependencies() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        let reg1 = register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "dependency-graph-mcp".to_string(),
                app_version: "0.1.0".to_string(),
                dependencies: vec![
                    dep("axum", "0.8.9"),
                    dep("sqlx", "0.8.6"),
                    dep("tokio", "1.54.1"),
                    dep("serde", "1.0.229"),
                ],
                ecosystem: None,
                replace_existing: Some(false),
                metadata: Some(json!({"owner": "polecatworks"})),
            },
        )
        .await
        .unwrap();
        assert_eq!(reg1.dependencies_upserted, 4);

        // Idempotent re-registration yields 0 duplicates
        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "dependency-graph-mcp".to_string(),
                app_version: "0.1.0".to_string(),
                dependencies: vec![dep("axum", "0.8.9"), dep("sqlx", "0.8.6")],
                ecosystem: None,
                replace_existing: Some(false),
                metadata: None,
            },
        )
        .await
        .unwrap();

        let reg2 = register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "graphrag".to_string(),
                app_version: "0.1.0".to_string(),
                dependencies: vec![
                    dep("axum", "0.8.9"),
                    dep("sqlx", "0.8.6"),
                    dep("serde", "1.0.210"),
                ],
                ecosystem: None,
                replace_existing: Some(false),
                metadata: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(reg2.dependencies_upserted, 3);

        // Register transitive crate dependencies
        register_dependency_dependencies(
            &pool,
            DependencyRegisterTransitiveRequest {
                name: "axum".to_string(),
                version: "0.8.9".to_string(),
                dependencies: vec![dep("tower", "0.5.3")],
                ecosystem: Some("crates.io".to_string()),
                replace_existing: None,
            },
        )
        .await
        .unwrap();

        // Direct + transitive lookup
        let deps = get_application_dependencies(
            &pool,
            AppGetDependenciesRequest {
                app_name: "dependency-graph-mcp".to_string(),
                app_version: "0.1.0".to_string(),
                include_transitive: Some(true),
                max_depth: Some(5),
            },
        )
        .await
        .unwrap();
        let tower = deps
            .dependencies
            .iter()
            .find(|d| d.name == "tower")
            .unwrap();
        assert_eq!(tower.hop_depth, 2);
        assert!(!tower.is_direct);
        assert_eq!(tower.path.len(), 3);

        // Common dependencies highlight exact matches and version fragmentation on serde
        let common = find_shared_dependencies(
            &pool,
            FindCommonDependenciesRequest {
                app_names: None,
                ecosystem: Some("crates.io".to_string()),
                include_transitive: Some(true),
                min_shared_count: Some(2),
            },
        )
        .await
        .unwrap();
        assert_eq!(common.apps_evaluated.len(), 2);
        let serde_group = common
            .shared_dependencies
            .iter()
            .find(|g| g.dependency_name == "serde")
            .unwrap();
        assert!(serde_group.has_version_fragmentation);
        assert_eq!(serde_group.versions_used, vec!["1.0.210", "1.0.229"]);

        let tower_group = common
            .shared_dependencies
            .iter()
            .find(|g| g.dependency_name == "tower")
            .unwrap();
        assert_eq!(tower_group.shared_by_count, 2);
        assert!(!tower_group.has_version_fragmentation);

        // Browse & delete
        let apps = list_applications(
            &pool,
            AppBrowseRequest {
                q: Some("graph".to_string()),
                limit: Some(10),
                offset: Some(0),
            },
        )
        .await
        .unwrap();
        assert_eq!(apps.len(), 2);

        let del = delete_application(
            &pool,
            AppDeleteRequest {
                app_name: "graphrag".to_string(),
                app_version: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(del.deleted_keys.len(), 2);

        test_support::truncate_graph(&pool).await;
    }

    #[tokio::test]
    async fn test_cyclic_service_dependency_terminates_cleanly() {
        let pool = test_support::test_pool().await;
        test_support::truncate_graph(&pool).await;

        register_application_dependencies(
            &pool,
            AppRegisterDependenciesRequest {
                app_name: "gateway".to_string(),
                app_version: "1.0.0".to_string(),
                dependencies: vec![DependencyInput {
                    name: "svc-a".to_string(),
                    version: "1.0.0".to_string(),
                    ecosystem: Some("internal-service".to_string()),
                    dependency_scope: Some("runtime".to_string()),
                    version_req: None,
                    metadata: None,
                }],
                ecosystem: Some("internal-service".to_string()),
                replace_existing: None,
                metadata: None,
            },
        )
        .await
        .unwrap();

        register_dependency_dependencies(
            &pool,
            DependencyRegisterTransitiveRequest {
                name: "svc-a".to_string(),
                version: "1.0.0".to_string(),
                dependencies: vec![dep("svc-b", "1.0.0")],
                ecosystem: Some("internal-service".to_string()),
                replace_existing: None,
            },
        )
        .await
        .unwrap();

        register_dependency_dependencies(
            &pool,
            DependencyRegisterTransitiveRequest {
                name: "svc-b".to_string(),
                version: "1.0.0".to_string(),
                dependencies: vec![dep("svc-a", "1.0.0")],
                ecosystem: Some("internal-service".to_string()),
                replace_existing: None,
            },
        )
        .await
        .unwrap();

        let res = get_application_dependencies(
            &pool,
            AppGetDependenciesRequest {
                app_name: "gateway".to_string(),
                app_version: "1.0.0".to_string(),
                include_transitive: Some(true),
                max_depth: Some(10),
            },
        )
        .await
        .unwrap();
        assert_eq!(res.dependencies.len(), 2);

        test_support::truncate_graph(&pool).await;
    }
}
