---
title: Fix several compile errors in one pass
date: "2026-11-03"
summary: Independent source errors can now be collected and shown together with their locations.
---

Compilation can now continue past independent errors in a schedule and report them as a batch. Each diagnostic includes its source line and span, making it easier to fix several issues before compiling again.
