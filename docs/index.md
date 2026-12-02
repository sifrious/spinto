---
layout: docs
title: Spinto docs
nav_title: Overview
permalink: /docs/
description: How Spinto reads Laravel for Rust's workflow store, and which versions it supports.
---

Spinto is in development and not released yet, so there are no installation docs yet. These pages describe how the development build works today. They're copied from the [`docs` folder](https://github.com/sifrious/spinto/tree/main/docs) on the `main` branch.

- [Compatibility](compatibility/) lists the `laravel-rust` versions Spinto is checked against, the workflow store columns it reads, and what the runtime doesn't record.
- [How Spinto reads runs](reader/) explains how the reader turns the workflow store's rows into runs, timelines, graphs and redacted payloads.

Installation, configuration and authorization docs will be added with the first release.
