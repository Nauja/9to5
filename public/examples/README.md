# Public example tests

Each top-level `.9t5` program has a companion `<slug>.test.yml` file, except
`blink.9t5`, `pico-time.9t5`, and `time.9t5`, which are long-running examples.
The CLI integration tests run each configured program with the step limit and
optional stdin, then compare stdout, stderr, and the process exit code exactly.

```yaml
max_steps: 10000
stdin: "input supplied to the program\n" # optional
# Or use stdin_file: input.txt, relative to this test file.
stdout: "expected output\n"
stderr: ""
exit_code: 0
```

Use a YAML block scalar for multiline output. Examples that intentionally fail
compilation or reach their step limit set the expected nonzero `exit_code` and
stderr text. Files under `docs/` are source examples compiled separately and do
not use this format.
