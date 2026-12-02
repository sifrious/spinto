---
layout: docs
title: Spinto docs
nav_title: Overview
permalink: /docs/
description: Install Spinto, read Laravel for Rust workflow runs with it, and run it safely in production.
---

Spinto is a dashboard for [Laravel for Rust](https://laravel.com/rust/docs) durable workflows. It runs inside your application, reads the workflow store, and never writes to it. These pages are copied from the [`docs` folder](https://github.com/sifrious/spinto/tree/main/docs) on the `main` branch.

## Getting started

- [Installation](installation/) adds Spinto to an application, decides who may open it, and lists its settings.
- [Deployment](deployment/) covers running it next to your own queue workers or on Laravel Cloud.
- [Compatibility](compatibility/) lists the `laravel-rust` versions Spinto is checked against, the workflow store columns it reads, and what the runtime doesn't record.

## Using Spinto

- [The reader](reader/) explains how Spinto turns the workflow store's rows into runs, timelines, graphs and redacted payloads.
- [Expected behaviors](checks/) shows how to declare the rules a run should follow, and how pass, fail, blocked and not run appear beside each run.
- [Queues](queues/) covers queue depth, failed jobs and batches, read from what the queue runtime already keeps.
- [Observations](observations/) describes the job attempts, step tries and worker check-ins Spinto records for itself.
- [MCP](mcp/) connects an agent to Spinto's read-only MCP server, and lists its tools.

## Operating

- [Security](security/) says who Spinto lets in, what it redacts, and how its pages are protected.
- [Recovery verification](recovery/) runs scripts that kill workers and lose jobs on purpose, and records what the runs and Spinto showed.
