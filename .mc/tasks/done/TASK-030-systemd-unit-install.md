---
id: TASK-030
aliases:
- TASK-030
title: 'deploy: systemd unit + install script (drop-in for neodem-so101.service)'
slug: systemd-unit-install
status: done
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- deploy
sprint: ''
depends_on:
- "[[TASK-029]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---


# deploy: systemd unit + install script

## Description

Replace `emai-rms/pi/neodem-so101.service` (which currently `ExecStart=/bin/bash hardware/start_so101.sh` → npm) with a unit that runs the Rust binary directly. Same env file, same dependency on the Python sidecar.

## Details

### Current state

- `../emai-rms/pi/neodem-so101.service` — current systemd unit
- `../robot-management-system/robot-agent/hardware/start_so101.sh` — current start chain (sidecar then npm)

### New unit (`deploy/neodem-so101.service`)

```ini
[Unit]
Description=NeoDEM SO-101 Robot Agent (Rust)
After=network.target neodem-so101-sidecar.service
Requires=neodem-so101-sidecar.service

[Service]
Type=simple
User=robot
WorkingDirectory=/home/robot/robot-agent.rs
EnvironmentFile=/home/robot/robot-agent.rs/.env
ExecStart=/home/robot/robot-agent.rs/bin/robot-agent
Restart=on-failure
RestartSec=5

[Install]
WantedBy=multi-user.target
```

The Python sidecar gets its own unit `neodem-so101-sidecar.service` (also new in this task) that runs `python hardware/so101_sidecar.py`. Splitting them lets systemd restart each independently.

### Install script (`deploy/install-pi.sh`)

```bash
#!/bin/bash
set -euo pipefail
# Run on the Pi after scp'ing the binary
sudo install -D bin/robot-agent /home/robot/robot-agent.rs/bin/robot-agent
sudo install -D deploy/neodem-so101.service /etc/systemd/system/neodem-so101.service
sudo install -D deploy/neodem-so101-sidecar.service /etc/systemd/system/neodem-so101-sidecar.service
sudo systemctl daemon-reload
sudo systemctl enable --now neodem-so101-sidecar
sudo systemctl enable --now neodem-so101
```

### Files to create/modify

- `deploy/neodem-so101.service`
- `deploy/neodem-so101-sidecar.service`
- `deploy/install-pi.sh`
- `deploy/.env.example` — copy from `../emai-rms/pi/.env.example`, trim out variables we don't read

## Test Strategy

- Dry-run on a test Pi: `systemctl status neodem-so101` shows active, `journalctl -u neodem-so101 -f` shows the bind log, `curl localhost:41243/health → ok`.
- Kill the daemon, observe systemd restart it within 5s.
- Stop the sidecar, observe the daemon either crash + restart or report sidecar errors in logs (depending on TASK-007 retry behavior).
%% mc-links: [[TASK-029]] %%
