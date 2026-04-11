---
id: TASK-037
aliases:
- TASK-037
title: 'deferred: Genkit/LLM tools (navigation, manipulation, status)'
slug: deferred-genkit-llm-tools
status: backlog
priority: 4
owner: ''
projects: []
customers: []
tags:
- deferred
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# deferred: Genkit/LLM tools

## Why deferred

`GEMINI_API_KEY` is **blank** in `../emai-rms/pi/.env.example`. The TS code instantiates Genkit at boot regardless, but no real call ever flows through it on the production data path — server pushes commands directly via `/api/v1/robots/:id/command`, not via `/api/v1/agents/converse`. The `tools/{navigation,manipulation,status}.ts` files are only consumed by the Genkit executor, which is never called.

Per `feedback_openrouter.md` memory: if we ever do bring LLM tools back, it's via OpenRouter, not Gemini directly.

## If we ever do this

- Crate: `async-openai = "0.24"` pointed at OpenRouter
- Tools as Rust functions registered in a `HashMap<&'static str, ToolFn>`
- Source: `../robot-management-system/robot-agent/src/agent/genkit.ts`, `agent-executor.ts`, `tools/{navigation,manipulation,status}.ts`

## Reactivation criteria

- Product wants LLM-driven robot conversations on the Pi
- A real key is set in the Pi env and the server starts pushing natural-language instructions
