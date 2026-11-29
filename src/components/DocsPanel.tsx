import { Offcanvas } from "react-bootstrap";
import { InstructionIcon } from "./InstructionIcons";

export function DocsPanel({
  show,
  onHide,
}: {
  show: boolean;
  onHide: () => void;
}) {
  return (
    <Offcanvas show={show} onHide={onHide} placement="end">
      <Offcanvas.Header closeButton>
        <Offcanvas.Title>Employee Handbook</Offcanvas.Title>
      </Offcanvas.Header>
      <Offcanvas.Body className="handbook">
        <h6>§1 — The machine</h6>
        <p>
          9to5 is an esoteric programming language whose program <em>is</em> a
          calendar. Every one-hour slot is a memory address; an event's title is
          its content. Memory is writable only during business hours,{" "}
          <strong>09:00–17:00</strong> — eight slots a day. Writing anywhere
          else is a non-writable-memory fault. The Bureau does not do overtime.
        </p>

        <h6>§2 — Execution</h6>
        <p>
          The program counter clocks in at the start slot (the earliest event,
          unless you shift-click another) and advances{" "}
          <strong>one working hour at a time</strong> — empty hours are no-ops
          it walks straight through, and 16:00 rolls over to 09:00 the next day
          (off-hours are skipped). Jumps override this. The program halts on{" "}
          <code>halt</code> — or the moment the counter reaches a day with{" "}
          <strong>no events at all</strong>:{" "}
          <em>a clear day is the end of the working week.</em>
        </p>

        <h6>§3 — Instructions (event titles)</h6>
        <table>
          <thead>
            <tr>
              <th>Title</th>
              <th>Effect</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <InstructionIcon name="print" />
                <code>print &lt;value&gt;</code>
                <br />
                <code>print #&lt;addr&gt;</code>
                <br />
                <code>print "Hello!"</code>
                <br />
                <code>print LF</code> · <code>print FF</code>
              </td>
              <td>
                print to the office printer. <code>print &lt;value&gt;</code>{" "}
                emits a single ASCII character: a value is a list of up to 8
                working-hour times whose bits form a byte (<code>9am</code> =
                bit 0 … <code>4pm</code> = bit 7) or a bare{" "}
                <code>&lt;addr&gt;</code> for a day's byte — e.g.{" "}
                <code>print 12pm, 3pm</code> prints <code>H</code> (72) and{" "}
                <code>print monday</code> prints monday's byte as a char.
                Boolean expressions (<code>not &lt;value&gt;</code>,{" "}
                <code>&lt;value&gt; is &lt;value&gt;</code>,{" "}
                <code>&lt;value&gt; has &lt;value&gt;</code>) print the word{" "}
                <code>true</code> or <code>false</code> instead of a byte — e.g.{" "}
                <code>print not monday</code> prints <code>true</code> when
                Monday is empty. <code>~&lt;value&gt;</code> is the bitwise
                complement and prints as a byte char (not true/false). E.g.{" "}
                <code>print monday is tuesday</code> prints <code>true</code>{" "}
                when the two days match. <code>print #&lt;addr&gt;</code> emits
                a whole null-terminated string from consecutive days starting at{" "}
                <code>&lt;addr&gt;</code>, stopping at the first null byte.{" "}
                <code>{'print "..."'}</code> emits the quoted text directly —
                no memory setup required (e.g.{" "}
                <code>{'print "Hello, World!"'}</code>).{" "}
                <code>print LF</code> and <code>print FF</code> print the
                linefeed and form-feed control characters via the{" "}
                <code>LF</code> / <code>FF</code> core library labels (available
                whenever any library is enabled).
                Output accumulates on one line; a newline (byte 10) starts a new
                line; form feed (byte 12) clears the printer tape.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="book" />
                <code>book &lt;addr&gt;</code>
                <br />
                <code>book #&lt;src&gt; &lt;dest&gt;</code>
              </td>
              <td>
                <code>book &lt;addr&gt;</code> drops a random funny note at the
                address (overwrites).{" "}
                <code>book #&lt;src&gt; &lt;dest&gt;</code> reads a
                null-terminated string from consecutive days starting at{" "}
                <code>&lt;src&gt;</code> and books it as the event title at{" "}
                <code>&lt;dest&gt;</code> (whole-day or hour-precise).
              </td>
            </tr>
            <tr>
              <td>
                <code>book 9am, 2pm &lt;day&gt;</code>
                <br />
                <code>book `Meeting A` 9am, `Meeting B` 2pm &lt;day&gt;</code>
              </td>
              <td>
                book a whole list at once: up to 8 items onto one whole-day
                address (static times only, any order, gaps allowed). Each item
                may optionally be prefixed with a backtick-delimited title (e.g.{" "}
                <code>book `Stand-up` 9am monday</code>); items without a title
                get a random funny note.
              </td>
            </tr>
            <tr>
              <td>
                <code>book 65 &lt;day&gt;</code>
              </td>
              <td>
                write an integer to the day's working-hour pattern (whole-day
                address only). Without a sign prefix the value is{" "}
                <strong>unsigned</strong> (0–255 for a single-day target). With
                an explicit <code>+</code> or <code>-</code> prefix (e.g.{" "}
                <code>book -1 monday</code>) the value is{" "}
                <strong>signed</strong> (−128..127). When the destination is a{" "}
                <strong>label name</strong> or an <strong>indirect</strong>{" "}
                reference (<code>*addr</code>), the value is written as a
                little-endian integer spanning exactly the label's width in
                bytes — unsigned by default, signed with a <code>+</code>/
                <code>-</code> prefix; values outside that range fault at
                runtime. Accepts decimal (<code>book 65 monday</code>
                ), hexadecimal (<code>book 0x41 monday</code>), binary (
                <code>book 0b01000001 monday</code>), or a single-character
                ASCII literal (<code>book 'A' monday</code>).
              </td>
            </tr>
            <tr>
              <td>
                <code>book true &lt;day&gt;</code>
                <br />
                <code>book false &lt;day&gt;</code>
              </td>
              <td>
                shorthand for <code>book 1</code> and <code>book 0</code> —
                writes a single unsigned byte.
              </td>
            </tr>
            <tr>
              <td>
                <code>book "Hello" &lt;day&gt;</code>
              </td>
              <td>
                store a null-terminated string across consecutive days starting
                at <code>&lt;day&gt;</code> (whole-day address only): each
                character's ASCII byte is written as that day's working-hour
                pattern, followed by a null byte (0) on the day after the last
                character. e.g. <code>book "ABC" monday</code> stores{" "}
                <code>A</code> (65) on Monday, <code>B</code> (66) on Tuesday,{" "}
                <code>C</code> (67) on Wednesday, and <code>0</code> on
                Thursday.
              </td>
            </tr>
            <tr>
              <td>
                <code>book 3.14 &lt;day&gt;</code>
              </td>
              <td>
                store a 32-bit float across 4 consecutive days starting at{" "}
                <code>&lt;day&gt;</code> (whole-day address only): the value is
                encoded as an IEEE 754 single-precision float in little-endian
                byte order, one byte per day. e.g. <code>book 3.14 monday</code>{" "}
                writes bytes <code>C3 F5 48 40</code> to Monday–Thursday. The
                dot is required to distinguish this from the integer form.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="free" />
                <code>free &lt;addr&gt;</code>
                <br />
                <code>free #&lt;addr&gt;</code>
              </td>
              <td>
                <code>free &lt;addr&gt;</code> clears a slot — a whole day (
                <code>free monday</code>) or one event (
                <code>free monday at 1pm</code>). If the address is a label name
                (or a reminder pointing to a label) and the label spans{" "}
                <em>n</em> days, all <em>n</em> days are cleared.{" "}
                <code>free #&lt;addr&gt;</code> clears every day of a
                null-terminated string starting at <code>&lt;addr&gt;</code>,
                stopping at the first null byte.
              </td>
            </tr>
            <tr>
              <td>
                <code>free 9am, 11am, 4pm &lt;day&gt;</code>
              </td>
              <td>
                clear a list of hours at once: up to 8 static times onto one
                whole-day address (any order, gaps allowed).
              </td>
            </tr>
            <tr>
              <td>
                <code>free from &lt;addr&gt; to &lt;addr&gt;</code>
              </td>
              <td>
                clear all events on every day from the first address to the
                second, inclusive. If the two addresses resolve to the same day
                the result is the same as a plain <code>free &lt;addr&gt;</code>
                . If the first address is after the second the range is
                automatically swapped. e.g.{" "}
                <code>free from next monday to next sunday</code> wipes the
                whole of next week.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="move" />
                <code>move &lt;a&gt; to &lt;b&gt;</code>
              </td>
              <td>
                like <code>copy</code>, but destructive — the moved events are
                cleared from the source. Every <code>copy</code> syntax works:
                plain (<code>move monday to friday</code>,{" "}
                <code>move monday at 1pm to friday at 2pm</code>), the list of
                selected hours (<code>move 9am, 10am monday to friday</code>),
                the combine forms (
                <code>move both &lt;a&gt; and &lt;b&gt; to &lt;c&gt;</code>,{" "}
                <code>move only &lt;a&gt; or/and &lt;b&gt; to &lt;c&gt;</code>
                ). The destination is always cleared first — a whole day (
                <code>move monday to friday</code> wipes Friday), a label span
                when <code>&lt;b&gt;</code> is a label name (or a reminder
                pointing to one), or a single slot when an hour is named.
                Sources are gathered before anything is cleared, so a
                destination may overlap a source (
                <code>move both monday and tuesday to tuesday</code>). If{" "}
                <code>&lt;a&gt;</code> is a label name (or a reminder pointing
                to a label) that spans <em>n</em> days, all <em>n</em> days are
                moved to consecutive days starting at <code>&lt;b&gt;</code>.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="copy" />
                <code>copy &lt;a&gt; to &lt;b&gt;</code>
              </td>
              <td>
                copy forward, non-destructive. A whole day (
                <code>copy monday to friday</code>), one event keeping its time
                (<code>copy monday at 1pm to friday</code>), or one event at a
                new time (<code>copy monday at 1pm to friday at 2pm</code>), or
                a list of selected hours kept at their time (
                <code>copy 9am, 10am monday to friday</code>). The destination
                is always cleared first — a whole day (
                <code>copy monday to friday</code> wipes Friday), a label span
                when <code>&lt;b&gt;</code> is a label name (or a reminder
                pointing to one), or a single slot when an hour is named. If{" "}
                <code>&lt;a&gt;</code> is a label name (or a reminder pointing
                to a label) that spans <em>n</em> days, all <em>n</em> source
                days are copied to <em>n</em> consecutive days starting at{" "}
                <code>&lt;b&gt;</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>copy both &lt;a&gt; and &lt;b&gt; to &lt;c&gt;</code>
              </td>
              <td>
                combine two sources onto <code>&lt;c&gt;</code>, matched by time
                of day (union of hours; on a clash <code>&lt;a&gt;</code> wins).{" "}
                <code>copy only &lt;a&gt; or &lt;b&gt; to &lt;c&gt;</code> keeps
                only the hours in exactly one source (xor);{" "}
                <code>copy only &lt;a&gt; and &lt;b&gt; to &lt;c&gt;</code>{" "}
                keeps only the hours in both (intersection).{" "}
                <code>&lt;c&gt;</code> is a whole day unless both sources name
                an hour. The destination is cleared first (whole day or label
                span, same rules as <code>copy</code>).
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="postpone" />
                <code>postpone &lt;addr&gt; by &lt;n&gt;h|d|w</code>
              </td>
              <td>
                shift events in place by a signed offset (<code>h</code>ours /{" "}
                <code>d</code>ays / <code>w</code>eeks; <code>by -2h</code>{" "}
                moves earlier). A whole day (<code>postpone monday by 1d</code>)
                shifts every event on that day; an hour-precise address (
                <code>postpone monday at 1pm by 2h</code>) shifts just that one
                event. Offsets chain and sum:{" "}
                <code>postpone monday by 1w 2d 3h</code>, and a term may be a
                day's byte value (<code>postpone monday by (friday)h</code> —
                the same <code>(day)</code> byte the value-scaled offset{" "}
                <code>+(day)d</code> reads). An event pushed past 16:00 wraps to
                the next day.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="advance" />
                <code>advance &lt;addr&gt; by &lt;n&gt;h|d|w</code>
              </td>
              <td>
                the mirror of <code>postpone</code>: identical syntax, but
                events move <em>earlier</em> (<code>advance monday by 2h</code>{" "}
                ≡ <code>postpone monday by -2h</code>; <code>by -2h</code> moves
                later). Same whole-day vs. hour-precise addressing and chained
                and value-scaled terms (<code>advance monday by (friday)h</code>
                ); an event pushed before 09:00 wraps to the previous day.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="swap" />
                <code>swap &lt;a&gt; with &lt;b&gt;</code> /{" "}
                <code>swap 9am, 10am &lt;day&gt; with &lt;day&gt;</code>
              </td>
              <td>
                exchange two events. Both whole days (
                <code>swap monday with friday</code> — every event trades day,
                keeping its hour), or both hour-precise (
                <code>swap monday at 9am with friday at 2pm</code> — the two
                cells trade contents); mixing the two faults. The list form
                swaps only the listed hours between two whole days,
                hour-for-hour (<code>swap 9am, 10am monday with friday</code>{" "}
                swaps each day's 9am and 10am with the other's). Sources are
                gathered before any write, so the two ends may overlap (even the
                same day).
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="jump" />
                <code>jump &lt;addr&gt;</code>
              </td>
              <td>
                continue from that slot onward. Leading <code>to</code> is
                tolerated. A whole-day target enters at 09:00 (the day's first
                working hour), so <code>jump to Monday</code> starts at the top
                of the day; an hour-precise target (
                <code>jump Monday at 1pm</code>) jumps exactly there.
              </td>
            </tr>
            <tr>
              <td>
                <code>jump &lt;addr&gt; if &lt;cond&gt;</code>
              </td>
              <td>
                jump when the condition holds; otherwise fall through. The
                operand is read as a byte — a value (a times-list byte or a bare{" "}
                <code>day</code>), a whole day, or a single{" "}
                <code>day at time</code> cell. A bare operand (
                <code>if friday</code>) fires when that byte is non-zero. Or
                compare it with <code>is</code>/<code>has</code> against another
                value — a times-list byte (<code>9am, 11am</code>), a bare{" "}
                <code>day</code>, <code>not &lt;value&gt;</code> (logical NOT —
                true when value is zero), or <code>~&lt;value&gt;</code>{" "}
                (bitwise complement): <code>is</code> matches the whole byte
                exactly, <code>has</code> matches a subset (so{" "}
                <code>is ~9am</code> matches an everything-but-9am day). A bare{" "}
                <code>if not friday</code> fires when Friday is empty.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="jump-back" />
                <code>jump back</code>
              </td>
              <td>
                return to the slot just after the most recent <code>jump</code>{" "}
                that was taken — <code>jump</code> keeps a return-address stack
                (a taken jump pushes the slot it leaves; a conditional jump that
                falls through pushes nothing), and <code>jump back</code> pops
                it, so jumps nest last-in-first-out. Faults if no jump is
                pending.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="call" />
                <code>call &lt;Lib&gt;.&lt;fn&gt;</code>
              </td>
              <td>
                run native JavaScript function <code>fn</code> from module{" "}
                <code>Lib</code> (§7), reading/writing the calendar directly —
                e.g. <code>call Draw.rct</code>. The qualifier is case-sensitive
                and works from any program; a bare <code>call &lt;fn&gt;</code>{" "}
                targets the current library's own module. Faults if unresolved.
              </td>
            </tr>
            <tr>
              <td>
                <code>call &lt;fn&gt; if &lt;cond&gt;</code>
              </td>
              <td>
                call when the condition holds; otherwise skip (fall through to
                the next slot). The condition uses exactly the same syntax as{" "}
                <code>jump … if</code>: a bare value fires when its byte is
                non-zero, and <code>is</code>/<code>has</code> comparisons work
                the same way. A qualified form is accepted too:{" "}
                <code>call Lib.fn if &lt;cond&gt;</code>.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="brief" />
                <code>brief &lt;addr&gt;</code>
                <br />
                <code>brief #&lt;addr&gt;</code>
              </td>
              <td>
                read from the <strong>Brief · input</strong> tray (queued beside
                the printer before you run). <code>brief &lt;addr&gt;</code>{" "}
                reads one byte and writes it into the day at{" "}
                <code>&lt;addr&gt;</code>. <code>brief #&lt;addr&gt;</code>{" "}
                reads a whole line (up to a newline or null terminator, neither
                copied) into consecutive days starting at{" "}
                <code>&lt;addr&gt;</code>, writes a null terminator after the
                last character. When the tray is empty, a popup prompts for more
                input; cancelling (or pressing <kbd>Esc</kbd>) treats the rest
                of the run as EOF and sets <code>BriefEof</code> to{" "}
                <code>1</code>.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="remind" />
                <code>remind me of &lt;date&gt;</code>
              </td>
              <td>
                a pointer cell. Stepping on it does nothing; dereference it with{" "}
                <code>*&lt;addr&gt;</code>.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="set-reminder" />
                <code>set reminder of &lt;date&gt; at &lt;addr&gt;</code>
              </td>
              <td>
                resolve the date <em>now</em> and file a reminder with the
                absolute result at the address.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="shelve" />
                <code>shelve &lt;addr&gt;</code>
              </td>
              <td>
                push the byte(s) at <code>&lt;addr&gt;</code> onto the{" "}
                <strong>Stack</strong> library's stack. The Stack library is
                always enabled and manages a downward-growing stack via the{" "}
                <code>Stack</code>, <code>StackTop</code>, and{" "}
                <code>StackBottom</code> labels. Any whole-day address works (
                <code>shelve monday</code>, <code>shelve MyLabel</code>, etc.).
                If the address is a label name (or a reminder pointing to a
                label) and the label spans <em>n</em> days, all <em>n</em> bytes
                are pushed <strong>last first</strong>: the byte at{" "}
                <code>
                  &lt;addr&gt; +(<em>n</em>−1)d
                </code>{" "}
                is pushed first (deepest), down to the byte at{" "}
                <code>&lt;addr&gt;</code> last (on top). A plain day address
                like <code>shelve monday</code> always pushes exactly 1 byte
                even if monday is the start of a labeled span. Faults on stack
                overflow.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="shelve" />
                <code>shelve [title] &lt;time&gt;, …</code>
              </td>
              <td>
                push 1 stack slot and write events at the listed hour slots
                — the stack analogue of{" "}
                <code>book [title] 9am, … &lt;day&gt;</code>. Each item
                writes one event on the new top-of-stack day at the given
                hour, using the backtick-quoted title (
                <code>{"`Meeting` 9am"}</code>), an address-sourced title (
                <code>#TitleAddr 9am</code>), or a random title when none
                is given. Up to 8 items. Faults on stack overflow.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="shelve" />
                <code>shelve &lt;int&gt;</code>
              </td>
              <td>
                push an integer literal directly onto the stack — no scratch day
                needed. The literal can be decimal, hex (<code>0x</code>),
                binary (<code>0b</code>), or a character (<code>'A'</code>).
                An optional type suffix (<code>i8</code>, <code>u8</code>,{" "}
                <code>i16</code>, <code>u16</code>, <code>i32</code>,{" "}
                <code>u32</code>) sets the width and signedness; without one,
                the width is 8 bits and the value is treated as signed if it
                carries an explicit sign (<code>+</code>/<code>-</code>),
                unsigned otherwise. Multi-byte values are pushed little-endian
                (low byte on top, matching{" "}
                <code>shelve&nbsp;&lt;addr&gt;</code>). <code>shelve true</code>{" "}
                and <code>shelve false</code> are shorthand for{" "}
                <code>shelve 1</code> / <code>shelve 0</code> as{" "}
                <code>u8</code>. Faults on stack overflow or when the value is
                out of range for the declared type.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="shelve" />
                <code>shelve &lt;float&gt;</code>
              </td>
              <td>
                push a 32-bit float literal onto the stack as 4 bytes
                little-endian (IEEE 754 single-precision), low byte on top —
                matching <code>book 3.14 &lt;day&gt;</code> byte layout. The
                literal must contain a decimal point (e.g.{" "}
                <code>shelve 3.14</code>, <code>shelve -0.5</code>,{" "}
                <code>shelve 1.</code>). Faults on stack overflow.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="shelve" />
                <code>shelve reminder of &lt;addr&gt;</code>
              </td>
              <td>
                push one slot onto the stack and file a reminder at its 9am
                pointing to <code>&lt;addr&gt;</code> — the stack equivalent of{" "}
                <code>set reminder of &lt;addr&gt; at …</code>. The slot's byte
                value is 0; the reminder is what carries the pointer. Useful for
                pushing an address reference onto the stack without needing a
                scratch calendar day. Faults on stack overflow.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="unshelve" />
                <code>unshelve &lt;addr&gt;</code>
              </td>
              <td>
                pop the top byte(s) from the stack and write them back to{" "}
                <code>&lt;addr&gt;</code>. Any whole-day address works. If the
                address is a label name (or a reminder pointing to a label)
                spanning <em>n</em> days, <em>n</em> bytes are popped; otherwise
                exactly 1. Because <code>shelve</code> leaves the first byte on
                top, <code>unshelve</code> restores bytes in address order: the
                top of the stack goes to <code>&lt;addr&gt;</code>, the next to{" "}
                <code>&lt;addr&gt; +1d</code>, and so on. A <code>shelve</code>/
                <code>unshelve</code> round-trip always restores the address
                exactly. Faults on stack underflow.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="label" />
                <code>label &lt;addr&gt; with &lt;name&gt;</code>
              </td>
              <td>
                name the whole day at <code>&lt;addr&gt;</code>. The address
                must resolve to a whole day (a weekday without a time, a label
                without a time, etc.); timed addresses fault. The name is a{" "}
                <strong>Capitalized label</strong> (auto-capitalized when
                typed). Optional span suffixes match the program format:{" "}
                <code>4d</code>, <code>1w</code>, <code>2y</code> (summed when
                several are given). Placement fails when the day falls inside
                another label's span or the new span would cover another label's
                start. If the name is already in use, it is removed from its old
                day and placed at the new address.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="unlabel" />
                <code>unlabel &lt;name&gt;</code>
              </td>
              <td>
                remove the named-day label <code>&lt;name&gt;</code> and its
                span. Faults when no such label exists or the name is a library
                entry point.
              </td>
            </tr>
            <tr>
              <td>
                <InstructionIcon name="halt" />
                <code>halt</code>
              </td>
              <td>stop. Go home.</td>
            </tr>
            <tr>
              <td>
                <code>Anything Capitalized</code>
              </td>
              <td>
                keywords are lowercase, so any title starting with a capital
                letter is just a note — ignored when stepped on.
              </td>
            </tr>
          </tbody>
        </table>

        <h6>§4 — Days are bytes</h6>
        <p>
          A day's eight working hours are eight bits — an event is a 1, a free
          slot is a 0, and <strong>16:00 is the most significant bit</strong>.
          Read a day column bottom to top and you are reading a binary number;
          its value is printed in each day's header.
        </p>

        <h6>§5 — Addresses</h6>
        <p>
          Resolved relative to the slot of the executing event. A day reference
          without a time keeps the current hour.
        </p>
        <table>
          <thead>
            <tr>
              <th>Form</th>
              <th>Examples</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>relative offsets (composable)</td>
              <td>
                <code>+2h</code> · <code>-1h</code> · <code>+1d +3h</code> ·{" "}
                <code>-1w</code>
              </td>
            </tr>
            <tr>
              <td>day words</td>
              <td>
                <code>today</code> · <code>tomorrow at 9am</code> ·{" "}
                <code>yesterday</code>
              </td>
            </tr>
            <tr>
              <td>weekdays (nearest occurrence, today counts)</td>
              <td>
                <code>friday</code> · <code>friday at 1pm</code>
              </td>
            </tr>
            <tr>
              <td>next/previous weekday</td>
              <td>
                <code>next monday</code> (skips a week) ·{" "}
                <code>previous friday</code> (strictly before)
              </td>
            </tr>
            <tr>
              <td>weeks</td>
              <td>
                <code>next week</code> · <code>previous week</code> (same
                weekday &amp; hour)
              </td>
            </tr>
            <tr>
              <td>absolute</td>
              <td>
                <code>2026-11-02</code> · <code>2026-11-02 at 13:00</code>
              </td>
            </tr>
            <tr>
              <td>bare time (today)</td>
              <td>
                <code>9am</code> · <code>13pm</code> (tolerated) ·{" "}
                <code>13:00</code>
              </td>
            </tr>
            <tr>
              <td>named day (label)</td>
              <td>
                <code>Mother's Day</code> · <code>Mother's Day at 9am</code> — a
                day you named (click a day header to add/edit/delete). Labels
                are letters/spaces/apostrophes, auto-capitalized, and never
                quoted; a Capitalized name is looked up as a label first, then
                falls back to the built-in day it spells (so <code>Friday</code>{" "}
                is your named day if there is one, else the weekday — lowercase{" "}
                <code>friday</code> is always the weekday).
              </td>
            </tr>
            <tr>
              <td>indirect (via a reminder)</td>
              <td>
                <code>*+1h</code> · <code>*monday at 1pm</code>
              </td>
            </tr>
            <tr>
              <td>any base + trailing offsets</td>
              <td>
                <code>monday +1d +1h</code> · <code>Mother's Day +1d</code> ·{" "}
                <code>*(monday +1d)</code> (shifts the lookup) vs{" "}
                <code>*monday +1d</code> (shifts the target)
              </td>
            </tr>
            <tr>
              <td>value-scaled offset (count = a day's byte)</td>
              <td>
                <code>+(monday)d</code> · <code>-(Mother's Day)h</code> ·{" "}
                <code>+(*friday)w</code> · <code>*(monday +(reg)d)</code>
              </td>
            </tr>
          </tbody>
        </table>

        <h6>§6 — Libraries</h6>
        <p>
          A <strong>library</strong> is a program you file alongside your own to
          borrow its routines. Open <strong>Program → Libraries…</strong> to
          enable or disable libraries for the current memo. An enabled library
          is loaded into the calendar <strong>before 1970-01-01</strong>,
          libraries stacking back day by day — the whole region before the epoch
          is <strong>archived: read-only from the desk</strong> (you can't
          click, drag, or relabel it, and each area is captioned with its
          library's name). Your running program <em>may</em> still write there
          with instructions — the archive is sealed to <em>staff</em>, not to{" "}
          <em>code</em>.
        </p>

        <h6>§7 — The Print library</h6>
        <p>
          Enable the <code>print</code> library (§7) to append to the{" "}
          <strong>output tape</strong> beside the desk. Most routines take their
          argument through <code>PrintVal</code> (a four-day register): lay out
          the value across those days, or <strong>file a 9am reminder</strong>{" "}
          on <code>PrintVal</code> pointing at a label — the same indirection
          pattern as Draw and Mathf. Nothing is printed until you{" "}
          <code>call</code> a Print routine; output accumulates on the tape
          until you read or clear it.
        </p>
        <table>
          <thead>
            <tr>
              <th>Register</th>
              <th>Span</th>
              <th>Role</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <code>PrintVal</code>
              </td>
              <td>4 days</td>
              <td>
                Shared argument register. For integers and floats, read four
                little-endian bytes across this span (or at the day a 9am
                reminder points to); for bytes and booleans, read a single byte
                the same way.
              </td>
            </tr>
          </tbody>
        </table>
        <table>
          <thead>
            <tr>
              <th>Call</th>
              <th>Effect</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <code>Print.int</code> · <code>signedInt</code>
              </td>
              <td>
                Append an unsigned or signed int32 (4 bytes LE) as decimal.
              </td>
            </tr>
            <tr>
              <td>
                <code>Print.byte</code> · <code>signedByte</code>
              </td>
              <td>
                Append an unsigned byte (0–255) or signed byte (−128..127) as
                decimal.
              </td>
            </tr>
            <tr>
              <td>
                <code>Print.str</code>
              </td>
              <td>
                Append a NUL-terminated string via the 9am reminder on{" "}
                <code>PrintVal</code> (one character per day).
              </td>
            </tr>
            <tr>
              <td>
                <code>Print.float</code>
              </td>
              <td>
                Append an IEEE-754 float32 (4 bytes LE) as decimal (same
                encoding as §10).
              </td>
            </tr>
            <tr>
              <td>
                <code>Print.bool</code>
              </td>
              <td>
                Append <code>true</code> when the byte is non-zero, otherwise{" "}
                <code>false</code>.
              </td>
            </tr>
          </tbody>
        </table>

        <h6>§8 — The Math library</h6>
        <p>
          Enable the <code>math</code> library (§7) for a{" "}
          <strong>variable-width integer ALU</strong> in the spirit of a 65816.
          The default width is <strong>8-bit</strong>; call{" "}
          <code>Math.m16</code> or <code>Math.m32</code> to widen both operands
          to 2 or 4 bytes (little-endian). Every operation writes{" "}
          <code>MathX</code> and sets the <code>MathZ</code>/ <code>MathN</code>{" "}
          flags; results wrap at the current width.
        </p>
        <table>
          <thead>
            <tr>
              <th>Register</th>
              <th>Span</th>
              <th>Role</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <code>MathX</code>
              </td>
              <td>1 / 2 / 4 days</td>
              <td>
                First operand <em>and</em> result accumulator. Span changes with{" "}
                <code>Math.m8</code> / <code>Math.m16</code> /{" "}
                <code>Math.m32</code>; default 1 day (8-bit). Binary routines
                compute <code>MathX = MathX op MathY</code> and leave{" "}
                <code>MathY</code> untouched; unary routines overwrite{" "}
                <code>MathX</code> in place.
              </td>
            </tr>
            <tr>
              <td>
                <code>MathY</code>
              </td>
              <td>1 / 2 / 4 days</td>
              <td>Second operand for binary and comparison operations.</td>
            </tr>
            <tr>
              <td>
                <code>MathZ</code>
              </td>
              <td>1 day</td>
              <td>
                Zero flag: <code>1</code> when the result is zero.
              </td>
            </tr>
            <tr>
              <td>
                <code>MathN</code>
              </td>
              <td>1 day</td>
              <td>
                Negative flag: <code>1</code> when the MSB of the result is set.
              </td>
            </tr>
            <tr>
              <td>
                <code>MathV</code>
              </td>
              <td>1 day</td>
              <td>
                Signed overflow flag — set by <code>add</code> and{" "}
                <code>sub</code>; cleared with <code>Math.clv</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>MathC</code>
              </td>
              <td>1 day</td>
              <td>
                Carry / borrow flag. Branch on it with{" "}
                <code>jump Carry if MathC</code>. Cleared with{" "}
                <code>Math.clc</code>, set with <code>Math.sec</code>.
              </td>
            </tr>
          </tbody>
        </table>
        <table>
          <thead>
            <tr>
              <th>Call</th>
              <th>Effect</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <code>Math.m8</code> · <code>m16</code> · <code>m32</code>
              </td>
              <td>
                Set operand width to 1 / 2 / 4 bytes (little-endian). Adjusts
                the span of both <code>MathX</code> and <code>MathY</code>.
                Default is <code>m8</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.add</code>
              </td>
              <td>
                ADC: <code>MathX = MathX + MathY + C</code>. Sets{" "}
                <code>MathC</code> on carry out, <code>MathV</code> on signed
                overflow. Clear <code>MathC</code> first (<code>Math.clc</code>)
                for a plain addition.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.sub</code>
              </td>
              <td>
                SBC: <code>MathX = MathX − MathY − (1−C)</code>. Sets{" "}
                <code>MathC</code> to <code>1</code> when there is no borrow,{" "}
                <code>MathV</code> on signed overflow. Set <code>MathC</code>{" "}
                first (<code>Math.sec</code>) for a plain subtraction.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.cmp</code>
              </td>
              <td>
                Flags from <code>MathX − MathY</code>; <code>MathX</code>{" "}
                unchanged. <code>MathC = 1</code> if <code>MathX ≥ MathY</code>,{" "}
                <code>MathZ = 1</code> if equal.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.mul</code>
              </td>
              <td>
                <code>MathX = MathX × MathY</code>. Sets <code>MathC</code> when
                the product overflows the current width.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.div</code>
              </td>
              <td>
                <code>MathX = ⌊MathX / MathY⌋</code> (integer division; result
                is <code>0</code> on division by zero).
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.mod</code>
              </td>
              <td>
                <code>MathX = MathX mod MathY</code> (result is <code>0</code>{" "}
                on division by zero).
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.min</code> · <code>max</code>
              </td>
              <td>
                <code>MathX = min(MathX, MathY)</code> /{" "}
                <code>max(MathX, MathY)</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.pow</code>
              </td>
              <td>
                <code>MathX = MathXᴹᵃᵗʰʸ</code> (integer). Sets{" "}
                <code>MathC</code> on overflow.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.inc</code> · <code>dec</code>
              </td>
              <td>
                Unary: <code>MathX ± 1</code> (wraps at current width).
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.neg</code> · <code>abs</code>
              </td>
              <td>Unary: negate / absolute value (signed, wraps).</td>
            </tr>
            <tr>
              <td>
                <code>Math.not</code>
              </td>
              <td>
                Unary: <code>MathX = ~MathX</code> (bitwise complement).
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.and</code> · <code>or</code> · <code>xor</code>
              </td>
              <td>
                Binary bitwise AND / OR / XOR:{" "}
                <code>MathX = MathX op MathY</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.shl</code> · <code>shr</code>
              </td>
              <td>
                Shift <code>MathX</code> left / right by 1 bit; the bit shifted
                out goes into <code>MathC</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.rol</code> · <code>ror</code>
              </td>
              <td>
                Rotate <code>MathX</code> left / right through{" "}
                <code>MathC</code>: the carry shifts in from one side while the
                bit shifted out becomes the new carry.
              </td>
            </tr>
            <tr>
              <td>
                <code>Math.clc</code> · <code>sec</code> · <code>clv</code>
              </td>
              <td>
                Clear <code>MathC</code> / set <code>MathC</code> / clear{" "}
                <code>MathV</code>.
              </td>
            </tr>
          </tbody>
        </table>

        <h6>§9 — The Mathf library</h6>
        <p>
          Enable the <code>mathf</code> library (§7) for a{" "}
          <strong>floating-point ALU</strong> over the byte calendar. Each float
          is an <strong>IEEE-754 float32</strong> in{" "}
          <strong>little-endian</strong> order — one byte per consecutive day,
          written as that day's working-hour pattern (§4).
        </p>
        <table>
          <thead>
            <tr>
              <th>Register</th>
              <th>Span</th>
              <th>Role</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <code>MathfX</code>
              </td>
              <td>4 days</td>
              <td>
                First operand <em>and</em> result accumulator. Unary routines
                overwrite <code>MathfX</code>; binary routines compute{" "}
                <code>MathfX = MathfX op MathfY</code> and leave{" "}
                <code>MathfY</code> untouched.
              </td>
            </tr>
            <tr>
              <td>
                <code>MathfY</code>
              </td>
              <td>4 days</td>
              <td>Second operand for binary and comparison routines.</td>
            </tr>
            <tr>
              <td>
                <code>MathfF</code>
              </td>
              <td>1 day</td>
              <td>
                Comparison <strong>flag</strong>: <code>1</code> when the test
                is true, <code>0</code> when false. Comparisons do not alter{" "}
                <code>MathfX</code> or <code>MathfY</code>.
              </td>
            </tr>
          </tbody>
        </table>
        <table>
          <thead>
            <tr>
              <th>Call</th>
              <th>Effect</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <code>Mathf.fromIntX</code> · <code>fromIntY</code>
              </td>
              <td>
                Read <code>MathfX</code>/<code>MathfY</code> as unsigned int32
                (4 bytes LE) and rewrite as float32.
              </td>
            </tr>
            <tr>
              <td>
                <code>Mathf.fromSignedIntX</code> · <code>fromSignedIntY</code>
              </td>
              <td>
                Same, interpreting the four bytes as a <strong>signed</strong>{" "}
                int32.
              </td>
            </tr>
            <tr>
              <td>
                <code>Mathf.toIntX</code>
              </td>
              <td>
                Round <code>MathfX</code> and write an unsigned int32 (4 bytes
                LE) across its four days.
              </td>
            </tr>
            <tr>
              <td>
                <code>Mathf.toSignedIntX</code>
              </td>
              <td>
                Round <code>MathfX</code> and write a signed int32 (4 bytes LE)
                across its four days.
              </td>
            </tr>
            <tr>
              <td>
                <code>Mathf.pi</code>
              </td>
              <td>
                Load π into <code>MathfX</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>Mathf.sin</code> · <code>cos</code> · <code>tan</code> ·{" "}
                <code>abs</code> · <code>sqrt</code> · <code>floor</code> ·{" "}
                <code>ceil</code> · <code>round</code> · <code>neg</code> ·{" "}
                <code>exp</code> · <code>log</code>
              </td>
              <td>
                Unary: <code>MathfX = fn(MathfX)</code>.
              </td>
            </tr>
            <tr>
              <td>
                <code>Mathf.add</code> · <code>sub</code> · <code>mul</code> ·{" "}
                <code>div</code> · <code>mod</code> · <code>min</code> ·{" "}
                <code>max</code> · <code>pow</code> · <code>atan2</code>
              </td>
              <td>
                Binary: <code>MathfX = MathfX op MathfY</code> (
                <code>MathfY</code> preserved).
              </td>
            </tr>
            <tr>
              <td>
                <code>Mathf.eq</code> · <code>ne</code> · <code>lt</code> ·{" "}
                <code>le</code> · <code>gt</code> · <code>ge</code>
              </td>
              <td>
                Compare <code>MathfX</code> and <code>MathfY</code>; set{" "}
                <code>MathfF</code> to <code>1</code> or <code>0</code> (
                operands preserved).
              </td>
            </tr>
          </tbody>
        </table>

      </Offcanvas.Body>
    </Offcanvas>
  );
}
