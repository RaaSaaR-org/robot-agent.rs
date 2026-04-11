# A/B shadow run — Rust daemon alongside TS daemon

This is the go/no-go runbook before cutting `robot-agent.rs` over to
production. It runs the Rust daemon on `:41244` next to the existing
TS daemon on `:41243` for at least one work session and validates
parity on every server-driven endpoint.

**Do not run this with the Rust daemon issuing motor commands at the
same time as the TS daemon.** Two writers on the same SO-101 = unsafe.
Pick one of:

- (a) Put the TS daemon in observer mode (no `POST /command`).
- (b) Give the Rust daemon its own physical arm + dedicated
  `so101_sidecar.py` on a non-default port (e.g. `:8766`) and let the
  TS daemon keep its sidecar at `:8765`.

## 1. Build + ship the binary

On the dev mac:

```bash
./scripts/build-pi.sh
scp target/aarch64-unknown-linux-gnu/release/robot-agent pi@robot:~/robot-agent-shadow
scp -r deploy pi@robot:~/deploy
```

## 2. Install the shadow unit on the Pi

The TASK-030 install script is idempotent but installs the unit as
`neodem-so101.service`, which collides with the existing TS unit.
For the shadow run, install by hand to a different unit name and a
different port:

```bash
ssh pi@robot
sudo install -D -o robot -g robot -m 0755 ~/robot-agent-shadow \
    /home/robot/robot-agent.rs/bin/robot-agent
sudo install -m 0644 ~/deploy/neodem-so101.service \
    /etc/systemd/system/neodem-so101-rust.service
```

Then `sudoedit /etc/systemd/system/neodem-so101-rust.service` and:

- rename the `Description=` to "NeoDEM SO-101 Robot Agent (Rust SHADOW)"
- drop the `Requires=neodem-so101-sidecar.service` line — the TS
  daemon's sidecar at `:8765` is still serving and we point at it.

Drop a shadow env file:

```ini
# /home/robot/robot-agent.rs/.env
PORT=41244
ROBOT_ID=so101-arm-001-shadow
ROBOT_NAME=SO101-Workshop-Shadow
ROBOT_MODEL=SO-101
ROBOT_TYPE=so101
ROBOT_CLASS=lightweight
SERVER_URL=http://100.x.x.VPS:3001
PUBLIC_URL=http://100.x.x.PI:41244
HARDWARE_SIDECAR_URL=http://localhost:8765
INITIAL_X=0.0
INITIAL_Y=0.0
INITIAL_ZONE=Workshop
INITIAL_FLOOR=1
```

Start it:

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now neodem-so101-rust
journalctl -u neodem-so101-rust -f
```

You should see the bind log on `:41244` and the polling loop tick.

## 3. Register the shadow robot with the server

Either add a second robot row to the RMS server config pointing at
`http://<pi>:41244`, or hit `/api/v1/register` from the shadow daemon:

```bash
curl http://localhost:41244/api/v1/register | jq
```

## 4. Validation matrix

Run each of these and tick the box. The TS daemon's responses are the
reference; diff against the Rust daemon's. JSON shapes must match —
specifically the `type` discriminator, `camelCase` field names, and
the `pagination` envelope on list endpoints.

```bash
# Get both responses and diff them
curl -s http://<pi>:41243/api/v1/health > /tmp/ts.json
curl -s http://<pi>:41244/api/v1/health > /tmp/rs.json
diff <(jq -S . /tmp/ts.json) <(jq -S . /tmp/rs.json)
```

| # | Scenario | Endpoint(s) | Pass criteria |
|---|---|---|---|
| 1 | server polls `/telemetry` for 1h | `GET /api/v1/robots/:id/telemetry` | no timeouts, sysinfo values plausible, joints update |
| 2 | server pushes 50 sequential commands | `POST /api/v1/robots/:id/command` | all return identical `RobotCommand` shape vs TS |
| 3 | server pushes a task queue | `POST /api/v1/robots/:id/tasks` then `GET .../tasks` | queue fills + drains in order, identical envelope |
| 4 | skill execute (each skill TS supports) | `POST /api/v1/robots/:id/skills/execute` | identical response shape |
| 5 | heartbeat watchdog | stop server heartbeat ↦ daemon e-stops | `/safety` shows `Triggered` within 30s (`HEARTBEAT_TIMEOUT`) |
| 6 | memory after 24h | `pgrep -f robot-agent` RSS | < TS daemon RSS over the same window |

For #6, the helper at `scripts/compare-rss.sh` samples both daemons
every minute into a CSV.

## 5. Memory baseline

Start `compare-rss.sh` in a tmux pane before the soak:

```bash
./scripts/compare-rss.sh > ~/rss-shadow-$(date +%Y%m%d).csv &
```

After 24 h, plot it (or just `awk '{ if (NR>1) print $0 }' | column -t`).
TS baseline at the start of TASK-152 was ~110 MB RSS for the daemon
itself. The Rust daemon should sit well under that — TASK-049's
post-startup measurement was ~15 MB on x86_64; expect ~25 MB on the Pi.

## 6. Pass / fail / cutover

**Pass**: 24 h shadow with no crash, every row in the matrix green,
RSS ratio Rust < TS. → file a cutover task to flip the production unit
to `neodem-so101.service` (the Rust one) and decommission the TS unit.

**Fail**: any wire-format mismatch, missing endpoint, or crash. File a
follow-up task referencing the journalctl excerpt and fix before
re-running. Do **not** cut over with known parity gaps.

## Teardown

```bash
sudo systemctl disable --now neodem-so101-rust
sudo rm /etc/systemd/system/neodem-so101-rust.service
sudo systemctl daemon-reload
```

Leave the binary in place for the next iteration.
