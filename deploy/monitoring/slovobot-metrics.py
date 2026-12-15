#!/usr/bin/env python3
# FILE: slovobot-metrics.py
"""Экспортер метрик словобота для Zabbix agent (UserParameter).

Путь на хосте: /opt/fleet-telemetry/slovobot-metrics.py

Опрашивает http://127.0.0.1:9095/healthz и http://127.0.0.1:9095/metrics
(timeout 3s, лимит чтения 128 KiB), фильтрует строки метрик строгим
allowlist regex и печатает результат для Zabbix:

    fleet_slovobot_exporter_up 1
    fleet_slovobot_healthz_ok <0|1>
    <отфильтрованные строки метрик>

При любой ошибке печатает:

    fleet_slovobot_exporter_up 0
    fleet_slovobot_healthz_ok 0
"""

import json
import re
import sys
import urllib.request

BASE = "http://127.0.0.1:9095"
TIMEOUT_S = 3
MAX_BYTES = 128 * 1024  # 128 KiB

# Строгий allowlist: только метрики словобота (slovobot_* / bot_*),
# опциональный один блок меток и числовое значение в конце строки.
ALLOWLIST = re.compile(
    r"^(?:slovobot|bot)_[a-z0-9_]+"
    r"(?:\{[a-z_]+=\"[A-Za-z0-9_.+\-]+\"(?:,[a-z_]+=\"[A-Za-z0-9_.+\-]+\")*\})?"
    r" [-+0-9.eE]+$"
)


def http_get(url):
    """GET с timeout и лимитом 128 KiB (лишнее обрезается)."""
    req = urllib.request.Request(url, headers={"User-Agent": "slovobot-metrics/1.0"})
    with urllib.request.urlopen(req, timeout=TIMEOUT_S) as resp:
        raw = resp.read(MAX_BYTES + 1)
        status = resp.status
    if len(raw) > MAX_BYTES:
        raise ValueError("Oversized loopback response")
    return status, raw.decode("utf-8", errors="replace")


def healthz_ok():
    """1 если healthz отвечает 200 и status=ok, иначе 0."""
    try:
        status, body = http_get(BASE + "/healthz")
        if status != 200:
            return 0
        data = json.loads(body)
        return 1 if isinstance(data, dict) and data.get("status") == "ok" else 0
    except Exception:
        return 0


def main():
    try:
        status, body = http_get(BASE + "/metrics")
        if status != 200:
            body = None
    except Exception:
        body = None

    metrics_ok = body is not None and "slovobot_updates_total " in body
    if not metrics_ok:
        print("fleet_slovobot_exporter_up 0")
        print("fleet_slovobot_healthz_ok 0")
        return 0

    filtered = []
    for line in body.splitlines():
        ln = line.strip()
        if ln and ALLOWLIST.match(ln):
            filtered.append(ln)

    print("fleet_slovobot_exporter_up 1")
    print("fleet_slovobot_healthz_ok %d" % healthz_ok())
    for ln in filtered:
        print(ln)
    return 0


if __name__ == "__main__":
    sys.exit(main())
