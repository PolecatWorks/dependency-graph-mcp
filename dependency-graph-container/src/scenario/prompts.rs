use crate::scenario::assertions::ScenarioAssertionsFile;
use crate::scenario::model::ScenarioDocument;
use std::fmt::Write;

/// Deterministically renders a multi-turn, role-based Markdown prompt pack from a domain-style
/// `ScenarioDocument` (and optional `ScenarioAssertionsFile`) for feeding to an MCP-connected LLM.
pub fn generate_prompt_pack(
    doc: &ScenarioDocument,
    assertions: Option<&ScenarioAssertionsFile>,
) -> String {
    let mut out = String::new();

    let _ = writeln!(out, "# LLM-via-MCP Prompt Pack: `{}`", doc.scenario.name);
    let _ = writeln!(out);
    if !doc.scenario.description.trim().is_empty() {
        let _ = writeln!(out, "> {}", doc.scenario.description.trim());
        let _ = writeln!(out);
    }
    let _ = writeln!(
        out,
        "Feed these prompts sequentially to any MCP-connected assistant (e.g., Gemini CLI, Claude Code, Cursor) pointed at `dependency-graph-mcp`. Before Turn 1, ensure the assistant reads `depgraph://docs/modeling-guide` and `depgraph://docs/taxonomy`."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "---");
    let _ = writeln!(out);

    // Turn 1: Application Engineer
    let _ = writeln!(
        out,
        "## Turn 1 — Application Engineer (Software & Transitive Dependencies)"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Please read `depgraph://docs/modeling-guide` first, then register the following applications, versions, and direct dependencies using `app_register_dependencies` (ecosystem defaults to `crates.io`):"
    );
    let _ = writeln!(out);
    for app in &doc.applications {
        let deps: Vec<String> = app
            .dependencies
            .iter()
            .map(|d| {
                let eco = d
                    .ecosystem
                    .as_deref()
                    .or(app.ecosystem.as_deref())
                    .unwrap_or("crates.io");
                format!("`{}` `{}` ({eco})", d.name, d.version)
            })
            .collect();
        let _ = writeln!(
            out,
            "- Application **`{}`** version **`{}`** depends on: {}",
            app.name,
            app.version,
            if deps.is_empty() {
                "(none)".to_string()
            } else {
                deps.join(", ")
            }
        );
    }
    if !doc.transitive_dependencies.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "Also record these transitive dependency relationships using `dependency_register_transitive`:"
        );
        let _ = writeln!(out);
        for td in &doc.transitive_dependencies {
            let reqs: Vec<String> = td
                .requires
                .iter()
                .map(|r| format!("`{}` `{}`", r.name, r.version))
                .collect();
            let _ = writeln!(
                out,
                "- Crate **`{}`** `{}` depends on: {}",
                td.dependency.name,
                td.dependency.version,
                reqs.join(", ")
            );
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "---");
    let _ = writeln!(out);

    // Turn 2: Platform SRE
    let _ = writeln!(
        out,
        "## Turn 2 — Platform SRE (Infrastructure Topology & Deployments)"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Now model our infrastructure and deployments using `infra_upsert_node`, `topology_link`, and `deployment_register`. Pay close attention to **global shared infrastructure** (omit `environment` / set `shared: true` so keys are `infra:<kind>:<name>`) versus **environment-dedicated infrastructure** (set `environment` so keys are `infra:<kind>:<env>:<name>`)."
    );
    let _ = writeln!(out);

    if !doc.infrastructure.shared.is_empty() {
        let _ = writeln!(
            out,
            "### Shared / Global Infrastructure (`environment` omitted)"
        );
        for node in &doc.infrastructure.shared {
            let _ = writeln!(out, "- `{}` named **`{}`**", node.node_kind, node.name);
        }
        let _ = writeln!(out);
    }

    for (env_name, nodes) in &doc.infrastructure.environments {
        let _ = writeln!(
            out,
            "### Environment-Dedicated Infrastructure (`environment: \"{env_name}\"`)"
        );
        for node in nodes {
            let _ = writeln!(out, "- `{}` named **`{}`**", node.node_kind, node.name);
        }
        let _ = writeln!(out);
    }

    if !doc.infrastructure.links.is_empty() {
        let _ = writeln!(out, "### Infrastructure Topology Links (`topology_link`)");
        for link in &doc.infrastructure.links {
            let _ = writeln!(
                out,
                "- `{}` **`{}`** `{}`",
                link.source, link.relation, link.target
            );
        }
        let _ = writeln!(out);
    }

    if !doc.deployments.is_empty() {
        let _ = writeln!(out, "### Deployments (`deployment_register`)");
        for dep in &doc.deployments {
            let env_label = dep.environment.as_deref().unwrap_or("default");
            let links_desc: Vec<String> = dep
                .links
                .iter()
                .map(|l| {
                    let scope = if l.shared == Some(true) {
                        "shared global"
                    } else if let Some(ref e) = l.environment {
                        e.as_str()
                    } else {
                        env_label
                    };
                    format!("`{}` `{}` `{}` ({scope})", l.relation, l.node_kind, l.name)
                })
                .collect();
            let _ = writeln!(
                out,
                "- Deployment **`{}`** for **`{}`** in environment **`{env_label}`**, linked via: {}",
                dep.name,
                dep.app,
                if links_desc.is_empty() {
                    "(no infra links)".to_string()
                } else {
                    links_desc.join("; ")
                }
            );
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "---");
    let _ = writeln!(out);

    // Turn 3: Data Engineer
    let _ = writeln!(
        out,
        "## Turn 3 — Data Engineer (Enterprise Data, API-Enrichment & Event Pipelines)"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Register each enterprise data, API-enrichment, and event pipeline atomically using `dataflow_register_pipeline`. Preserve exact node names, domains, environments (`shared: true` for cross-environment shared platforms), edge `criticality`, `redundancy_group`, and `trigger_condition` (`on_success`, `on_failure`, `scheduled`)."
    );
    let _ = writeln!(out);

    for pipeline in &doc.data_pipelines {
        let def_env = pipeline.default_environment.as_deref().unwrap_or("default");
        let _ = writeln!(
            out,
            "### Pipeline: **`{}`** (default environment: `{def_env}`)",
            pipeline.name
        );
        let _ = writeln!(out);
        let _ = writeln!(out, "**Nodes:**");
        for n in &pipeline.nodes {
            let alias = n.alias.as_deref().unwrap_or(n.name.as_str());
            let dom = n.domain.as_deref().unwrap_or("default");
            let env_str = if n.shared == Some(true) {
                "shared (environment: null)".to_string()
            } else {
                n.environment
                    .as_deref()
                    .or(pipeline.default_environment.as_deref())
                    .unwrap_or("default")
                    .to_string()
            };
            let mode_str = n
                .delivery_mode
                .map(|m| format!(", delivery_mode: `{}`", m.as_str()))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- alias `{alias}`: layer `{}` / kind `{}` / name **`{}`** (domain: `{dom}`, env: `{env_str}`{mode_str})",
                n.layer.as_str(),
                n.node_kind,
                n.name
            );
        }
        let _ = writeln!(out);
        let _ = writeln!(out, "**Links:**");
        for l in &pipeline.links {
            let mut attrs = Vec::new();
            if let Some(c) = l.criticality {
                attrs.push(format!("criticality=`{}`", c.as_str()));
            }
            if let Some(ref r) = l.redundancy {
                attrs.push(format!("redundancy=`{r}`"));
            }
            if let Some(ref g) = l.redundancy_group {
                attrs.push(format!("redundancy_group=`{g}`"));
            }
            if let Some(tc) = l.trigger_condition {
                attrs.push(format!("trigger_condition=`{}`", tc.as_str()));
            }
            let attr_str = if attrs.is_empty() {
                String::new()
            } else {
                format!(" [{}]", attrs.join(", "))
            };
            let _ = writeln!(
                out,
                "- `{}` **`{}`** `{}`{attr_str}",
                l.source,
                l.relation.as_str(),
                l.target
            );
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "---");
    let _ = writeln!(out);

    // Turn 4: Reliability & Isolation Auditor
    let _ = writeln!(
        out,
        "## Turn 4 — Reliability & Isolation Auditor (Verification Questions)"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Using the graph you just populated, run the MCP analysis tools (`analyze_blast_radius`, `analyze_environment_coupling`, `analyze_spof_risks`, `analyze_lineage`) to answer:"
    );
    let _ = writeln!(out);

    if let Some(a) = assertions {
        let mut idx = 1usize;
        for br in &a.blast_radius {
            let env_scope = br
                .environment
                .as_deref()
                .map(|e| format!(" (scoped to environment `{e}`)"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "{idx}. **Blast Radius (`{}`)**: Simulate failure of `{}`{env_scope}. Report `total_outage` vs. `degraded` impacts, `impacted_environments`, and any `activated_failure_handlers`.",
                br.name,
                br.failed_node_keys.join("`, `")
            );
            idx += 1;
        }
        for ec in &a.environment_coupling {
            let envs = ec
                .environments
                .as_ref()
                .map(|v| v.join(", "))
                .unwrap_or_else(|| "all environments".to_string());
            let _ = writeln!(
                out,
                "{idx}. **Environment Isolation (`{}`)**: Run `analyze_environment_coupling` across `{envs}` (include_software={}) and list all shared runtime/data dependencies and environment boundary crossings.",
                ec.name,
                ec.include_software.unwrap_or(false)
            );
            idx += 1;
        }
        for spof in &a.spof_risks {
            let env_str = spof.environment.as_deref().unwrap_or("all");
            let _ = writeln!(
                out,
                "{idx}. **SPOF Ranking (`{}`)**: Run `analyze_spof_risks` for environment `{env_str}` and report the highest-impact single points of failure.",
                spof.name
            );
            idx += 1;
        }
        for lin in &a.lineage {
            let _ = writeln!(
                out,
                "{idx}. **Lineage Trace (`{}`)**: Trace `{}` of `{}` across all 6 layers.",
                lin.name, lin.direction, lin.node_key
            );
            idx += 1;
        }
    } else {
        let _ = writeln!(
            out,
            "1. Run `analyze_environment_coupling` across all modeled environments to detect shared runtime dependencies and boundary crossings."
        );
        let _ = writeln!(
            out,
            "2. Run `analyze_spof_risks` for `prod` to rank the highest-impact single points of failure."
        );
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "---");
    let _ = writeln!(out);
    let _ = writeln!(out, "## Automated Verification");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "After the LLM finishes Turns 1–3, verify the live graph using the two-layer checker:"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "```bash");
    let _ = writeln!(
        out,
        "# Check both structural graph diff AND behavioral risk assertions:"
    );
    let _ = writeln!(out, "make scenario-check");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "# Or grade behavioral risk assertions only (tolerant of minor LLM naming variations):"
    );
    let _ = writeln!(out, "make scenario-check-behavioral");
    let _ = writeln!(out, "```");

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::assertions::tests::acme_assertions_path;
    use crate::scenario::model::tests::acme_env_path;

    #[test]
    fn test_generate_prompt_pack_covers_all_acme_finops_elements() {
        let env_raw = std::fs::read_to_string(acme_env_path()).unwrap();
        let assert_raw = std::fs::read_to_string(acme_assertions_path()).unwrap();
        let doc: ScenarioDocument = serde_yaml::from_str(&env_raw).unwrap();
        let assertions = ScenarioAssertionsFile::parse_yaml(&assert_raw).unwrap();

        let md = generate_prompt_pack(&doc, Some(&assertions));
        assert!(md.contains("Turn 1 — Application Engineer"));
        assert!(md.contains("Turn 2 — Platform SRE"));
        assert!(md.contains("Turn 3 — Data Engineer"));
        assert!(md.contains("Turn 4 — Reliability & Isolation Auditor"));
        assert!(md.contains("billing-api"));
        assert!(md.contains("orders-api"));
        assert!(md.contains("cloudflare-global"));
        assert!(md.contains("egress-fw"));
        assert!(md.contains("partner-sftp"));
        assert!(md.contains("redundancy_group=`fx-rates`"));
        assert!(md.contains("trigger_condition=`on_failure`"));
        assert!(md.contains("analyze_environment_coupling"));

        let checked_in_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../examples/acme-finops/PROMPTS.md");
        let checked_in = std::fs::read_to_string(checked_in_path)
            .expect("examples/acme-finops/PROMPTS.md must exist");
        assert_eq!(
            checked_in, md,
            "examples/acme-finops/PROMPTS.md is out of sync; run `make scenario-prompts`"
        );
    }
}
