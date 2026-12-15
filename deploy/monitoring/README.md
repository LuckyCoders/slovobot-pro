# Мониторинг slovobot-pro (Zabbix + Grafana + Loki + Tempo)

Готовый комплект для подключения `slovobot-pro` к стеку наблюдаемости:

- `slovobot-metrics.py`: скрипт-экспортер для `zabbix_agent2` (`UserParameter=fleet.slovobot.exporter,/usr/bin/python3 /opt/fleet-telemetry/slovobot-metrics.py`). Опрашивает локальные `http://127.0.0.1:9095/healthz` и `/metrics` со строгим allowlist (`slovobot_*` и `bot_*`).
- `grafana-slovobot-dashboard.json`: дашборд Grafana (поддерживает светлую и темную темы) с 4 слоями наблюдаемости:
  - Статус и 4 KPI-карточки (активность чатов, сбои и ограничения Telegram, очередь и пул БД, память и активные задачи).
  - Графики Zabbix: активность, сбои/429, очередь и пул БД, память, использование функций (цитаты, LLM, рассылки).
  - Графики и таблица трассировок Tempo (TraceQL: число запросов за 5 мин, p95 скорости ответа, последние запросы).
  - Журналы Loki: ошибки/предупреждения бота, полный журнал бота и журнал PostgreSQL.

## Быстрый старт

1. Включите в `.env` бота сервер метрик (`METRICS_ADDR=127.0.0.1:9095`) и при необходимости экспорт трассировок (`OTEL_EXPORTER_OTLP_ENDPOINT=http://<alloy-host>:4318/v1/traces`).
2. Разместите `slovobot-metrics.py` на хосте бота (`chmod 0755`) и добавьте `UserParameter` в `/etc/zabbix/zabbix_agent2.d/slovobot.conf`:
   ```ini
   UserParameter=fleet.slovobot.exporter,/usr/bin/python3 /opt/fleet-telemetry/slovobot-metrics.py
   ```
3. Создайте в Zabbix master item `fleet.slovobot.exporter` (Zabbix agent active, Text, `60s`, history `2d`) и dependent items по шаблону Prometheus pattern (для gauge: `Prometheus pattern`, для counter: `Prometheus pattern` -> `Change per second`).
4. Импортируйте `grafana-slovobot-dashboard.json` в Grafana (`Dashboards -> Import`) и выберите ваши датасорсы `Zabbix`, `Loki` и `Tempo`.
