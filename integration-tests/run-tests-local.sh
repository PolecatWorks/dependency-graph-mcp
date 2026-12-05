#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPORT_DIR="${ROBOT_REPORT_DIR:-${SCRIPT_DIR}/reports}"
VENV_DIR="${SCRIPT_DIR}/.venv"

mkdir -p "${REPORT_DIR}"

if [ ! -d "${VENV_DIR}" ]; then
  python3 -m venv "${VENV_DIR}"
fi
"${VENV_DIR}/bin/pip" install --quiet --disable-pip-version-check -r "${SCRIPT_DIR}/requirements.txt"

export BE_BASE_URL="${BE_BASE_URL:-http://127.0.0.1:8080}"
export HAMS_BE_URL="${HAMS_BE_URL:-http://127.0.0.1:8079}"
export PYTHONPATH="${SCRIPT_DIR}/lib:${PYTHONPATH:-}"

"${VENV_DIR}/bin/robot" \
  --outputdir "${REPORT_DIR}" \
  --loglevel INFO \
  "${SCRIPT_DIR}/tests"
