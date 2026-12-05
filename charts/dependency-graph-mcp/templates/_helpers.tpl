{{- define "dependency-graph-mcp.name" -}}
{{- .Chart.Name | trunc 63 | trimSuffix "-" -}}
{{- end -}}

{{- define "dependency-graph-mcp.fullname" -}}
{{- .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- end -}}

{{- define "dependency-graph-mcp.labels" -}}
app.kubernetes.io/name: {{ include "dependency-graph-mcp.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end -}}

{{- define "dependency-graph-mcp.selectorLabels" -}}
app.kubernetes.io/name: {{ include "dependency-graph-mcp.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end -}}
