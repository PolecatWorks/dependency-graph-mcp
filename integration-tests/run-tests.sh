#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
NAMESPACE="${KUBE_NAMESPACE:-$(kubectl config view --minify --output 'jsonpath={..namespace}')}"
REPORT_DIR="${ROBOT_REPORT_DIR:-${SCRIPT_DIR}/reports}"
mkdir -p "${REPORT_DIR}"

BE_POD_IP="$(kubectl get pod -n "${NAMESPACE}" -l app.kubernetes.io/name=dependency-graph-mcp -o jsonpath='{.items[0].status.podIP}')"
RUNNER_POD="$(kubectl get pod -n "${NAMESPACE}" -l app=robot-test-runner -o jsonpath='{.items[0].metadata.name}')"

kubectl exec -n "${NAMESPACE}" "${RUNNER_POD}" -- mkdir -p /tests /reports
kubectl cp "${SCRIPT_DIR}/requirements.txt" "${NAMESPACE}/${RUNNER_POD}:/tests/requirements.txt"
kubectl cp "${SCRIPT_DIR}/lib" "${NAMESPACE}/${RUNNER_POD}:/tests/lib"
kubectl cp "${SCRIPT_DIR}/fixtures" "${NAMESPACE}/${RUNNER_POD}:/tests/fixtures"
kubectl cp "${SCRIPT_DIR}/tests" "${NAMESPACE}/${RUNNER_POD}:/tests/tests"
kubectl cp "${SCRIPT_DIR}/../examples" "${NAMESPACE}/${RUNNER_POD}:/tests/examples"

kubectl exec -n "${NAMESPACE}" "${RUNNER_POD}" -- bash -lc "
  pip install --quiet -r /tests/requirements.txt &&
  PYTHONPATH=/tests/lib \
  BE_BASE_URL=http://dependency-graph-mcp:80 \
  HAMS_BE_URL=http://${BE_POD_IP}:8079 \
  robot --outputdir /reports --loglevel INFO /tests/tests
"

kubectl cp "${NAMESPACE}/${RUNNER_POD}:/reports/." "${REPORT_DIR}/"
