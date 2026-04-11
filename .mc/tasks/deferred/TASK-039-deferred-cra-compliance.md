---
id: TASK-039
aliases:
- TASK-039
title: 'deferred: compliance log + secure boot + device identity (CRA Art. 13)'
slug: deferred-cra-compliance
status: backlog
priority: 4
owner: ''
projects: []
customers: []
tags:
- deferred
- compliance
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# deferred: CRA compliance machinery

## Why deferred

`DeviceIdentityManager`, `SecureBootVerifier`, `ComplianceLogClient`, and `SecureUpdateClient` are all wired at TS boot but have no runtime callers on the production data path — they emit startup events to a compliance log nobody reads yet. This is forward-looking infrastructure for the EU Cyber Resilience Act, not a current operational requirement.

## If we ever do this

Per CRA Art. 13 we'll eventually need:
- Tamper-evident device identity (TPM-backed key, attestation challenge/response)
- Secure boot chain attestation
- Append-only compliance log (startup, shutdown, AI decisions, safety events) with tamper detection
- Signed OTA updates with rollback
- Source: `../robot-management-system/robot-agent/src/security/device-identity.ts`, `src/security/secure-boot.ts`, `src/compliance/ComplianceLogClient.ts`, `src/updates/SecureUpdateClient.ts`

## Reactivation criteria

- Legal flags CRA compliance as a release blocker
- A real compliance log backend exists on the server side that consumes the events
