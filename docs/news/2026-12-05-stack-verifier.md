---
title: Stack verification catches errors before execution
date: "2026-12-05"
summary: The compiler now checks instruction stack effects and reports incompatible flows before producing a calendar.
---

The SCK compiler checks stack effects across program control flow before it emits a calendar. When paths reach an instruction with incompatible stack states, the compiler can report the problem at its source location instead of leaving it for runtime.
