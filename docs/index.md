---
layout: docs
title: Introduction
nav_title: Introduction
permalink: /docs/
description: Start with the Quickstart, then install Spinto, watch your Laravel for Rust workflows, and keep it safe in production.
---

Spinto is a dashboard for [Laravel for Rust](https://laravel.com/rust/docs) durable workflows. It runs inside your application, reads the workflow store, and never writes to it. These pages are copied from the [`docs` folder](https://github.com/sifrious/spinto/tree/main/docs) on the `main` branch.

If you want to see it first, [watch the tour](../tour/). If you're ready to try it, start with the [Quickstart](quickstart/).

## Getting started

- [Quickstart](quickstart/) takes you from a clone to a dashboard showing a real run, in about five minutes.
- [Installation](installation/) adds Spinto to your application, decides who may open it, and lists its settings.
- [Deployment](deployment/) shows how to run it next to your own queue workers or on Laravel Cloud.
- [Compatibility](compatibility/) lists the `laravel-rust` versions Spinto is checked against, the workflow store columns it reads, and what the runtime doesn't record.

## Watching your workflows

- [The reader](reader/) explains how Spinto turns the workflow store's rows into runs, timelines, graphs and redacted payloads.
- [Expected behaviors](checks/) shows how to declare the rules a run should follow, and how pass, fail, blocked and not run appear beside each run.
- [Queues](queues/) shows queue depth, failed jobs and batches, read from what the queue runtime already keeps.
- [Observations](observations/) covers the job attempts, step tries and worker check-ins Spinto records for itself.
- [MCP](mcp/) connects your agent to Spinto's read-only MCP server, and lists its tools.

## Security and recovery

- [Security](security/) explains who Spinto lets in, what it redacts, and how its pages are protected.
- [Recovery verification](recovery/) runs scripts that kill workers and lose jobs on purpose, and records what the runs and Spinto showed.
