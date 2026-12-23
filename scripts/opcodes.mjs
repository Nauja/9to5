// Render the low-level 9to5 instruction set reference to language/public/9to5_instruction_set.html.
// Usage: node scripts/opcodes.mjs (uses only Node.js built-ins)
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const helloProgramPath = join(root, "public/examples/hello.9t5");
const helloProgramSource = readFileSync(helloProgramPath, "utf8").replace(/\s+$/, "");
const actionSummaries = {
  "Halt": "Stops execution when its condition passes.",
  "On": "Moves the data pointer to an address.",
  "Book": "Writes a value or copies address data to the data pointer.",
  "Book not": "Stores the logical negation of a value at the data pointer.",
  "Book flip": "Bitwise-complements a value at the data pointer.",
  "Merge": "Combines source events with the data pointer day.",
  "Free": "Clears bits or a typed value.",
  "Swap": "Exchanges typed values with an address.",
  "Overbook": "Adds a value to the data pointer integer.",
  "Underbook": "Subtracts a value from the data pointer integer.",
  "Recur": "Multiplies the data pointer integer by a value or address.",
  "Settle": "Replaces DP with its absolute value, optionally reading from an address.",
  "Inc": "Increments the integer at an address without moving the data pointer.",
  "Dec": "Decrements the integer at an address without moving the data pointer.",
  "Compare": "Stores a value for later conditional branches.",
  "Dispatch": "Invokes a host syscall with inline arguments or an address-provided ID.",
  "Shift": "Shifts the data pointer integer.",
  "Shift roll": "Rotates the data pointer integer within its type's width.",
  "Shelve": "Pushes data onto the machine stack.",
  "Unshelve": "Pops stack data into calendar memory.",
  "Unshelve as": "Pops stack data using a selected source type.",
  "Handoff": "Transfers execution to an address.",
  "Consult": "Calls an address and saves the caller's return context.",
  "Return": "Returns to the caller when its condition passes.",
};
const card = (name, syntax, variants, detail, before, after, state = "", detailExtra = "", warning = "") =>
  ({ name, syntax, variants, action: actionSummaries[name], detail, detailExtra, warning, before, after, state });
const cards = [
  card("Halt", "halt [if <relation> [value|address] | true | false]", "Halt(BranchCondition)", "A condition can compare the data pointer value with the saved `compare` value or an inline value/address. `if true` and `if false` test whether the data pointer value is nonzero or zero directly.", [["DP", "A-B----"]], [["DP", "A-B----"]], "The instruction pointer stops when halt is taken; otherwise execution continues at the next instruction."),
  card("On", "on <address>", "OnLabel / OnRecordField", "A plain label selects its day. An indexed or field path selects a typed value within the label. Existing events at the destination are untouched.", [["MON", "A-B----"], ["TUE", "--C----"]], [["MON", "A-B----"], ["TUE", "--C----"]], "`on Particles[1].x` aims at the x field in record 1; the following data instructions use that field's scalar type."),
  card("Book", "book <value> | book <address> | book", "Book(WordValue) / BookLabel / BookRecordField / BookData", "A numeric value replaces the destination. Address form copies calendar data from the source across the destination's span; equal-span array labels copy their full arrays. Bare form marks the current target occupied.", [["DP", "--A----"]], [["DP", "A-----C"]], "0x41 sets bits 0 and 6: 09:00 and 16:00.", "In a value position, &address resolves the full path and yields its day number as U14."),
  card("Book not", "book not | book not <value> | book not <address>", "BookNot(WordValue) / BookNot{address} / BookNotData", "Logical NOT stores 1 when the integer at the data pointer is zero, otherwise 0. An operand supplies the value to test; bare form tests the value already there.", [["DP", "A-B----"]], [["DP", "-------"]], "The nonzero value 0x05 becomes 0; a zero operand becomes 1."),
  card("Book flip", "book flip | book flip <value> | book flip <address>", "BookFlip(WordValue) / BookFlip{address} / BookFlipData", "Bitwise-complements the operand within the 7- or 14-bit integer width of the data-pointer value and writes the result there. Bare form complements the value already at DP.", [["DP", "A-B----"]], [["DP", "-C-DEFG"]], "0x05 becomes 0x7A for a 7-bit integer: bits 1, 3, 4, 5, and 6 are set."),
  card("Merge", "merge [only-or|only-and] <value|address>", "Merge(MergeArgKind)", "The opcode's `MergeArgKind` selects OR, XOR, or AND and the operand form. The operand follows in a program word; record-field operands also carry a record path. OR keeps set events from either operand, XOR keeps events set in exactly one operand, and AND keeps only shared events.", [["SRC", "A-B----"], ["DP", "-CB---D"]], [["SRC", "A-B----"], ["DP", "ACB---D"]], "The default `merge` is OR; `merge only-or` selects XOR and `merge only-and` selects AND."),
  card("Free", "free [<value>|<address>]", "Free(WordValue) / Free{address}", "A word value supplies a mask that clears selected bits at the data pointer. A plain label address clears that label's typed span; a record-field address supplies a mask for the data pointer.", [["DP", "A-BC--D"]], [["DP", "--B---D"]], "Mask 0x05 selects 09:00 and 11:00."),
  card("Swap", "swap <address>", "SwapLabel / SwapRecordField", "Exchanges the scalar value at the address with the scalar value at the data pointer, converting each value to the recipient's type.", [["SRC", "A-B----"], ["DP", "-C---D-"]], [["SRC", "-C---D-"], ["DP", "A-B----"]], "The two values exchange places; each is converted to the type of its destination."),
  card("Overbook", "overbook [<value>|<address>]", "Overbook(WordValue) / Overbook{address}", "Adds at the data-pointer integer's 7- or 14-bit width, wrapping on overflow.", [["DP", "AB-----"]], [["DP", "A-B----"]], "0x03 + 0x02 = 0x05. Set bits move from 09/10 to 09/11."),
  card("Underbook", "underbook [<value>|<address>]", "Underbook(WordValue) / Underbook{address}", "Subtracts at the integer width of the data-pointer value, wrapping on underflow.", [["DP", "A-B----"]], [["DP", "AB-----"]], "0x05 - 0x02 = 0x03. Set bits move from 09/11 to 09/10."),
  card("Recur", "recur <value> | recur <address>", "Recur(WordValue) / Recur{address}", "Multiplies the data-pointer integer by the operand, wrapping at its 7- or 14-bit width.", [["DP", "A-B----"]], [["DP", "A-B----"]], "With DP = 3, recur 4 stores 12 at DP."),
  card("Settle", "settle | settle <address>", "Settle / Settle{address}", "Bare settle replaces the signed integer at the data pointer with its absolute value. Address form reads an integer from that address and stores its absolute value at the data pointer. The most-negative value wraps to itself.", [["SRC", "A-B----"], ["DP", "-------"]], [["SRC", "A-B----"], ["DP", "A------"]], "With −5 (0x7B) at DP or the address, settle writes 5 at DP; an address source remains unchanged."),
  card("Inc", "inc <address>", "IncLabel / IncRecordField", "", [["COUNT", "A------"]], [["COUNT", "-A-----"]], "COUNT changes from 1 to 2; DP stays where it was."),
  card("Dec", "dec <address>", "DecLabel / DecRecordField", "", [["COUNT", "-A-----"]], [["COUNT", "A------"]], "COUNT changes from 2 to 1; DP stays where it was."),
  card("Compare", "compare <value|address>", "Compare(WordValue) / Compare{address}", "Save the operand and its label kind in the machine's compare register. The calendar value is not written; a later branch compares the current data pointer value with this saved value.", [["DP", "A-B----"]], [["DP", "A-B----"]], "Compare stores 0x05 and its value kind. The day byte is unchanged."),
  card("Dispatch", "<syscall>([value|address, ...])", "DispatchSyscall(U7 syscall ID) / DispatchWord(WordArgKind)", "The opcode identifies a syscall directly or through an immediate ID. Explicit arguments are encoded as typed shelve instructions in right-to-left source order; an `unshelve` argument contributes to the count but emits no shelve instruction. The sequence ends with a ShelveChar of the total argument count followed by the zero-word terminator; at most 127 arguments are allowed. The runtime executes the shelves up to that terminator. The host pops the count before handling arguments; the leftmost source argument is then on top. Syscall calls require parentheses, including calls with no arguments.", [["DP", "A------"]], [["DP", "A------"]]),
  card("Shift", "shift [by <value|address>]", "Shift{address forms}", "The operand is truncated to the data-pointer integer width and interpreted as signed two's complement. Positive counts shift toward higher bit positions (ASL); negative counts shift toward lower positions (LSR). Bits shifted out are discarded; omitted `by` means +1.", [["DP", "A-B---C"]], [["DP", "-A-B---"]], "A +1 shift moves set bits toward later hours and drops the 16:00 bit. A negative count moves toward earlier bit positions."),
  card("Shift roll", "shift roll [by <value|address>]", "ShiftRoll{address forms}", "The signed count, truncated to the data-pointer integer width, selects direction. Positive counts rotate toward higher bit positions; negative counts rotate toward lower positions. Omitted `by` means +1.", [["DP", "A-B---C"]], [["DP", "C-A-B--"]], "A +1 shift roll moves each bit one position higher and wraps the highest bit to the lowest."),
  card("Shelve", "shelve | shelve <value> | shelve <address>", "ShelveData / Shelve{typed immediates and addresses}", "Each stack record starts with a one-cell LabelKind tag. Strings and arrays then store their U14 payload length; record aggregates store their U14 type index and ArrayRecord element count before the value bytes.", [["DP", "A-B----"]], [["DP", "A-B----"]], "Shelving a U7 value stores its type tag and payload on the stack.", "The stack top is the LabelKind tag. Strings and arrays follow it with a U14 payload length; records follow it with a U14 type index, and ArrayRecord also has a U14 element count. In a value position, &address yields the resolved day number as U14. Boolean and character literals use U7; syscall literals use U14 IDs."),
  card("Unshelve", "unshelve | unshelve discard | unshelve <address>", "UnshelveData(bool) / Unshelve{addresses}", "Reads the stack LabelKind tag to determine the payload type and span. Strings and arrays also read their U14 payload length; records read their U14 type index and ArrayRecord element count. Address form converts the popped value to the destination type.", [["DP", "-------"]], [["DP", "A-B----"]], "A shelved value is read using its stored type tag and written at DP."),
  card("Unshelve as", "unshelve as | unshelve as <value | address | record-field-type>", "UnshelveAsData / UnshelveAsWord / UnshelveAsExtended", "Bare `unshelve as` uses the type at the data pointer to interpret the stack payload. An explicit type overrides the stack tag when determining the source type and payload span, then converts the value to the data-pointer type. The runtime checks that the requested span fits in the available stack, but cannot determine whether it ends at a stack-value boundary. A value or address operand must yield a `type` value; a record-field type is resolved statically.", [["DP", "-------"]], [["DP", "A-B----"]], "A U14 stack payload unshelved as U7 reads one cell and writes 0x05 at DP.", "", "Warning: `unshelve as` is dangerous. Its requested span may consume only part of a stack value and corrupt the remaining stack data. Use it only when you know the stack layout."),
  card("Handoff", "handoff <address> [if <relation> [value|address] | true | false]", "Handoff{address forms}", "A relation alone compares the current data pointer value with the saved `compare` value. Add a value or address after the relation, for example `if == 3` or `if != Limit`, to compare directly with it and save its resolved value and type in the compare register. A following relational handoff or consult can reuse it. The operator and target form are encoded in a `BranchArgKind` value on the opcode. Direct labels always follow as a full label operand; record paths use the extended record-path operand.", [["PC", "A------"], ["TARGET", "---B---"]], [["PC", "A------"], ["TARGET", "---B---"]], "A passing condition jumps PC to TARGET; otherwise execution advances normally."),
  card("Consult", "consult <address> [if <relation> [value|address] | true | false]", "Consult{address forms}", "A relation alone compares the current data pointer value with the saved `compare` value. Add a value or address after the relation, for example `if == 3` or `if != Limit`, to compare directly with it and save its resolved value and type in the compare register. A following relational handoff or consult can reuse it. The operator and target form are encoded in a `BranchArgKind` value on the opcode. Direct labels always follow as a full label operand; record paths use the extended record-path operand. A false condition advances without creating a return frame.", [["PC", "A------"], ["TARGET", "---B---"]], [["PC", "A------"], ["TARGET", "---B---"]], "A passing condition calls TARGET and preserves the caller's compare value."),
  card("Return", "return [if <relation> [value|address] | true | false]", "Return(BranchCondition)", "A condition can compare the data pointer value with the saved `compare` value or an inline value/address. A taken return restores the caller instruction pointer, data pointer, and compare value; a false condition continues at the next instruction and leaves the frame on the stack.", [["CALL", "A------"], ["TARGET", "---B---"]], [["CALL", "A------"], ["TARGET", "---B---"]], "A taken return restores the caller context; otherwise it advances normally."),
];
const missingActionSummaries = cards.filter((entry) => !entry.action).map((entry) => entry.name);
if (missingActionSummaries.length) {
  throw new Error(`Missing action summaries for: ${missingActionSummaries.join(", ")}`);
}
const opcodeFamilies = [
  ["Pace", ["Halt"]],
  ["Cursor", ["On"]],
  ["Calendar", ["Book", "Book not", "Book flip", "Free", "Merge", "Swap"]],
  ["Arithmetic", ["Overbook", "Underbook", "Recur", "Settle", "Inc", "Dec", "Shift", "Shift roll"]],
  ["Compare", ["Compare"]],
  ["Control", ["Handoff", "Consult", "Return"]],
  ["Stack", ["Shelve", "Unshelve", "Unshelve as"]],
  ["Host", ["Dispatch"]],
];
const bytecodeSource = readFileSync(join(root, "crates/lang/src/bytecode.rs"), "utf8");
const bytecodeEnum = bytecodeSource.split("pub enum Bytecode {")[1]?.split("\n}")[0];
if (!bytecodeEnum) throw new Error("Could not find the Bytecode enum");
const bytecodeVariants = [...bytecodeEnum.matchAll(/^\s{4}([A-Za-z][A-Za-z0-9_]*)\s*(?:\(([^)]*)\)|\{([^}]*)\})?\s*(?:=\s*([^,]+))?\s*,/gm)].map((match, index) => {
  const fields = (match[2] ?? match[3] ?? "").split(",").map((field) => field.trim()).filter(Boolean)
    .map((field) => field.includes(":") ? field.split(":").at(-1).trim() : field);
  const boolCount = fields.filter((type) => type === "bool").length;
  return {
    name: match[1],
    opcode: /^\d+$/.test(match[4] ?? "") ? Number(match[4]) : index,
    bytes: match[1] === "Merge" ? "4+" : match[1] === "DispatchExtended" ? "6+" : match[1] === "DispatchWord" ? "5+" : match[1] === "DispatchSyscall" || match[1] === "DispatchLabel" ? "4+" : match[1].endsWith("Extended") ? "6+" : match[1].endsWith("Word") ? 4 : 2,
    boolCount,
    boolBytes: Array(boolCount).fill("00"),
  };
}).sort((left, right) => left.opcode - right.opcode);
const opcodes = bytecodeVariants.map(({ name }) => name);
if (opcodes.length > 128) throw new Error("Bytecode enum exceeds the 7-bit opcode space");
const icons = {
  "Halt": "halt", "On": "on", "Book": "book", "Book not": "book", "Book flip": "book",
  "Merge": "copy", "Free": "free", "Swap": "swap", "Overbook": "overbook", "Underbook": "underbook", "Recur": "recur", "Settle": "settle", "Compare": "compare",
  "Shift": "shift", "Shift roll": "shift-roll", "Dispatch": "dispatch",
  "Shelve": "shelve", "Unshelve": "unshelve", "Unshelve as": "unshelve", "Handoff": "handoff",
  "Consult": "consult", "Return": "return", "Inc": "inc", "Dec": "dec",
};
const instructionIcon = (entry) => `icons/actions/${icons[entry.name]}.svg`;

const escapeHtml = (value) => String(value).replace(/[&<>"']/g, (char) => ({
  "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
}[char]));
const hex = (value) => value.toString(16).padStart(2, "0").toUpperCase();
const opcodeValue = (variant) => {
  return hex(bytecodeVariants.find(({ name }) => name === (variant.opcodeName ?? variant.name))?.opcode ?? variant.opcode);
};
const slug = (value) => value.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const sectionForVariant = (name) => name.startsWith("BookNot")
  ? cards.find((entry) => entry.name === "Book not")
  : name.startsWith("BookFlip")
  ? cards.find((entry) => entry.name === "Book flip")
  : name === "BookData"
  ? cards.find((entry) => entry.name === "Book")
  : name.startsWith("UnshelveAs")
      ? cards.find((entry) => entry.name === "Unshelve as")
      : cards.filter((entry) => name.toLowerCase().startsWith(entry.name.replace(/\s/g, "").toLowerCase()))
    .sort((a, b) => b.name.replace(/\s/g, "").length - a.name.replace(/\s/g, "").length)[0];

// Verify every instruction has a bytecode opcode (some sections share one).
const cardOpcodeIndex = (entry) => {
  const index = opcodes.findIndex((name) => sectionForVariant(name) === entry);
  if (index < 0) throw new Error(`No Bytecode variant for instruction card ${entry.name}`);
  return index;
};
for (const entry of cards) cardOpcodeIndex(entry);
const familyIndex = new Map();
const instructionIndex = new Map();
opcodeFamilies.forEach(([family, names], familyPosition) => {
  names.forEach((name, instructionPosition) => {
    familyIndex.set(name, familyPosition);
    instructionIndex.set(name, instructionPosition);
  });
});
const ungroupedInstructions = cards.filter((entry) => !familyIndex.has(entry.name)).map((entry) => entry.name);
const missingInstructions = opcodeFamilies.flatMap(([, names]) => names).filter((name) => !cards.some((entry) => entry.name === name));
if (ungroupedInstructions.length || missingInstructions.length) {
  throw new Error(`Opcode family mismatch; ungrouped: ${ungroupedInstructions.join(", ")}; missing: ${missingInstructions.join(", ")}`);
}
cards.sort((left, right) => familyIndex.get(left.name) - familyIndex.get(right.name)
  || instructionIndex.get(left.name) - instructionIndex.get(right.name));

const cardsPerPage = 3;
const pages = [{ intro: true, cards: [] }, ...Array.from({ length: Math.ceil(cards.length / cardsPerPage) }, (_, i) => ({
  cards: cards.slice(i * cardsPerPage, (i + 1) * cardsPerPage),
}))];

function renderCalendar(rows) {
  const hours = [9, 10, 11, 12, 13, 14, 15, 16];
  const slots = (pattern) => {
    if (pattern.length !== 7) throw new Error(`Calendar pattern must contain 7 slots: ${pattern}`);
    return [...pattern];
  };
  const dayByte = (pattern) => {
    return slots(pattern).reduce((byte, event, bit) => byte | (event === "-" ? 0 : 1 << bit), 0);
  };
  return `<table class="calendar"><thead><tr><th>Hour</th>${rows.map(([label, pattern]) => `<th>${escapeHtml(label)} 0x${hex(dayByte(pattern))}</th>`).join("")}</tr></thead><tbody>${hours.map((hour) => `<tr${hour === 12 ? ' class="disabled-slot"' : ""}><th>${String(hour).padStart(2, "0")}:00</th>${rows.map(([, pattern]) => {
    if (hour === 12) return '<td class="disabled" title="12:00 is reserved; events are not allowed"></td>';
    const slotIndex = hour < 12 ? hour - 9 : hour - 10;
    const event = slots(pattern)[slotIndex];
    return `<td class="${event === "-" ? "empty" : "event"}">${event === "-" ? "" : escapeHtml(event)}</td>`;
  }).join("")}</tr>`).join("")}</tbody></table>`;
}

function variantMode(variant) {
  if (variant.displayMode) return variant.displayMode;
  if (["Halt", "Return"].includes(variant.name)) return "implied";
  if (variant.name === "Merge") return "merge-arg";
  if (variant.name.endsWith("Extended")) return "extended";
  if (variant.name.endsWith("I7")) return "i7";
  if (variant.name.endsWith("Bool")) return "bool";
  if (variant.name.endsWith("U7")) return "u7";
  if (variant.name.endsWith("Char")) return "char";
  if (variant.name.endsWith("RecordField")) return "record-field";
  if (variant.name.endsWith("Label")) return "label";
  if (["BookData", "BookNotData", "BookFlipData", "Settle", "ShelveData", "UnshelveData", "UnshelveDiscard", "UnshelveAsData"].includes(variant.name)) return "implied";
  return "immediate";
}

function assemblerFor(entry, variant, mode) {
  if (entry.name === "Merge") return "merge [only-or|only-and] <value|address>";
  if (mode === "bool") return `${entry.name.toLowerCase()} <bool>`;
  if (entry.name === "Unshelve as" && variant.name === "UnshelveAsWord") return "unshelve as <value | record-field-type>";
  if (variant.name === "UnshelveAsExtended") return "unshelve as <address>";
  if (mode === "u7") {
    if (entry.name === "Shift" || entry.name === "Shift roll") return `${entry.name.toLowerCase()} by <u7>`;
    return `${entry.name.toLowerCase()} <u7>`;
  }
  if (mode === "i7") {
    if (entry.name === "Shift" || entry.name === "Shift roll") return `${entry.name.toLowerCase()} by <i7>`;
    return `${entry.name.toLowerCase()} <i7>`;
  }
  if (mode === "char") {
    const valueBranch = entry.syntax.split(" | ").find((branch) => branch.includes("<value>"));
    return (valueBranch ?? `${entry.name.toLowerCase()} <value>`)
      .replace(/\[?\s*<value>\s*\|\s*<address>\s*\]?/g, "<char>")
      .replace(/<value>/g, "<char>");
  }
  if (mode === "extended") {
    if (["Handoff", "Consult"].includes(entry.name)) {
      return `${entry.name.toLowerCase()} <record path> [if <condition>]`;
    }
    if (entry.name === "Dispatch") return "<syscall>([value|address, ...])";
    if (entry.name === "Shelve") return "shelve <record path>";
    if (entry.name === "Unshelve") return "unshelve <record path>";
    if (entry.name === "Settle") return "settle <record path>";
    return `${entry.name.toLowerCase()} <record path>`;
  }
  if (mode === "record-field") {
    const recordPath = "<record path>";
    if (entry.name === "Handoff" || entry.name === "Consult") {
      return `${entry.name.toLowerCase()} ${recordPath} [if <relation> [value] | true | false]`;
    }
    if (entry.name.startsWith("Date ")) {
      return `date ${entry.name.slice("Date ".length).toLowerCase()} of ${recordPath}`;
    }
    return `${entry.name.toLowerCase()} ${recordPath}`;
  }
  if (mode === "label") {
    if (entry.name === "Handoff" || entry.name === "Consult") {
      return `${entry.name.toLowerCase()} <label> [if <relation> [value] | true | false]`;
    }
    if (entry.name.startsWith("Date ")) {
      return `date ${entry.name.slice("Date ".length).toLowerCase()} of <label>`;
    }
    return `${entry.name.toLowerCase()} <label>`;
  }
  if (entry.name === "Shelve" && mode.startsWith("immediate")) return "shelve <value>";
  if (entry.name === "Book not") {
    if (mode === "implied") return "book not";
    if (mode === "immediate") return "book not <value>";
    return "book not <label>";
  }
  if (entry.name === "Book flip") {
    if (mode === "implied") return "book flip";
    if (mode === "immediate") return "book flip <value>";
    return "book flip <label>";
  }
  if (entry.name === "Dispatch") {
    return "<syscall>([value|address, ...])";
  }
  if (entry.name.startsWith("Date ")) {
    const component = entry.name.slice("Date ".length).toLowerCase();
    const operand = ({ label: "<label>" })[mode];
    return `date ${component} of ${operand}`;
  }
  if (entry.name === "Shift") {
    const prefix = "shift";
    if (mode === "immediate") return `${prefix} [by <value>]`;
    if (mode === "label") return `${prefix} by <label>`;
  }
  if (entry.name === "Shift roll") {
    const prefix = "shift roll";
    if (mode === "immediate") return `${prefix} [by <value>]`;
    if (mode === "label") return `${prefix} by <label>`;
  }
  if (entry.name === "Halt") return "halt [if <relation> [value|address] | true | false]";
  if (entry.name === "Return") return "return [if <relation> [value|address] | true | false]";
  if (entry.name === "Handoff" || entry.name === "Consult") {
    const branchAddress = ({
    label: "<label>",
    })[mode];
    return `${entry.name.toLowerCase()} ${branchAddress} [if <relation> | true | false]`;
  }
  if (variant.name === "UnshelveDiscard") return "unshelve discard";
  const addressOperand = ({
    label: "<label>",
  })[mode];
  let syntax = entry.syntax;
  if (mode === "implied") {
    const bare = syntax.split(" | ").find((branch) => !branch.includes("<"));
    return bare ?? entry.name.toLowerCase();
  }
  if (addressOperand) {
    syntax = syntax.split(" | ").find((branch) => branch.includes("<address>") || branch.includes("<value|address>")) ?? syntax;
    syntax = syntax.replace(/[[(]?\s*<value>\s*\|\s*<address>\s*[)\]]?/g, addressOperand)
      .replace(/<value\|address>/g, addressOperand)
      .replace(/<address>/g, addressOperand);
    if (!syntax.includes(addressOperand)) {
      syntax = `${entry.name.toLowerCase()} ${addressOperand}`;
    }
  } else {
    const valueBranch = syntax.split(" | ").find((branch) => branch.includes("<value>"));
    syntax = (valueBranch ?? `${entry.name.toLowerCase()} <value>`)
      .replace(/[[(]?\s*<value>\s*\|\s*<address>\s*[)\]]?/g, "<value>")
      .replace(/<value\|address>/g, "<value>");
  }
  if (variant.name.includes("OnlyOr")) syntax = syntax.replace("[only-or|only-and]", "only-or");
  else if (variant.name.includes("OnlyAnd")) syntax = syntax.replace("[only-or|only-and]", "only-and");
  else syntax = syntax.replace("[only-or|only-and] ", "");
  return syntax;
}

function renderAddressingTable(entry) {
  let variants = bytecodeVariants.filter(({ name }) => sectionForVariant(name) === entry);
  if (["Handoff", "Consult"].includes(entry.name)) {
    const branchArgs = [
      ["always", 0], ["==", 2], ["!=", 4], ["<", 6], [">", 8],
      ["<=", 10], [">=", 12], ["true", 14], ["false", 16], ["expr", 18],
    ];
    const fullOpcode = variants.find(({ name }) => name === entry.name);
    const fullBranches = fullOpcode ? [
      { ...fullOpcode, name: `${entry.name}FullLabel`, opcodeName: entry.name, displayMode: "label", bytes: "4", branchArgs },
      { ...fullOpcode, name: `${entry.name}FullRecord`, opcodeName: entry.name, displayMode: "record-field", bytes: "6+", branchArgs: branchArgs.map(([label, arg]) => [label, arg + 1]) },
    ] : [];
    variants = fullBranches;
  }
  if (entry.name === "Unshelve") {
    const sharedUnshelve = bytecodeVariants.find(({ name }) => name === "UnshelveData");
    if (sharedUnshelve) {
      variants = [
        { ...sharedUnshelve, name: "UnshelveData", opcodeName: "UnshelveData", boolBytes: ["00"] },
        { ...sharedUnshelve, name: "UnshelveDiscard", opcodeName: "UnshelveData", boolBytes: ["01"] },
        ...variants.filter(({ name }) => name !== "UnshelveData"),
      ];
    }
  }
  if (!variants.length) return "";
  let rows;
  if (["Handoff", "Consult"].includes(entry.name)) {
    const modes = ["label", "record-field"];
    rows = modes.map((mode) => {
      const group = variants.filter((variant) => variantMode(variant) === mode);
      if (!group.length) return "";
      let syntax = assemblerFor(entry, group[0], mode);
      const opcodeList = group.map((variant) => {
        if (variant.branchArgs) {
          return variant.branchArgs.map(([label, argument]) => `${label} ${opcodeValue(variant)}/${hex(argument)}`).join(" / ");
        }
        const branchMatch = variant.name.match(/^(?:Handoff|Consult)(Eq|Ne|Lt|Gt|Le|Ge|True|False|Expr)?(?:Immediate|Extended|Label)$/);
        const [, relation] = branchMatch;
        const label = ({ undefined: "always", Eq: "==", Ne: "!=", Lt: "<", Gt: ">", Le: "<=", Ge: ">=", True: "true", False: "false", Expr: "expr" })[relation];
        return `${label} ${opcodeValue(variant)}`;
      }).join(" / ");
      const addressing = mode === "label" ? "label" : "record path";
      return `<tr><td>${escapeHtml(addressing)}</td><td><code>${escapeHtml(syntax)}</code></td><td class="opcode-number">${opcodeList}</td><td>${group[0].bytes}</td></tr>`;
    }).join("");
  } else {
    const categoryOrder = { implied: 0, bool: 1, char: 2, u7: 3, i7: 4, "merge-arg": 5, immediate: 6, "immediate-u14": 5, label: 7, extended: 8, "record-field": 8 };
    const orderedVariants = [...variants].sort((left, right) => {
      const category = (variant) => {
        if (variant.name.endsWith("Label")) return "label";
        return variantMode(variant);
      };
      return (categoryOrder[category(left)] ?? 4) - (categoryOrder[category(right)] ?? 4);
    });
    const regularRows = orderedVariants.map((variant) => {
      const mode = variantMode(variant);
      const assemblerMode = mode;
      const addressing = mode === "label"
        ? "label"
        : mode === "char"
          ? "character"
        : mode === "bool"
          ? "bool"
        : entry.name === "Shelve" && mode.startsWith("immediate")
          ? `word${mode === "immediate" ? "" : `, ${mode.slice("immediate-".length)}`}`
          : mode === "immediate" ? "word" : mode;
      const syntax = assemblerFor(entry, variant, assemblerMode);
      const shownAddressing = ({
        "record-field": "record field",
        "record-field-value": "record array, literal index",
        "record-field-label": "record array, label index",
      })[mode] ?? addressing;
      const row = `<tr><td>${escapeHtml(shownAddressing)}</td><td><code>${escapeHtml(syntax)}</code></td><td class="opcode-number">${opcodeValue(variant)}</td><td>${variant.bytes}</td></tr>`;
      return row;
    }).join("");
    rows = regularRows;
  }
  return `<div class="variant-table-wrap"><table class="variants"><thead><tr><th>Addressing</th><th>Assembler</th><th>Opcode</th><th>Bytes</th></tr></thead><tbody>${rows}</tbody></table></div>`;
}

function opcodeMapLabel(variant, section) {
  if (variant.name === "Halt") return "halt";
  if (variant.name === "Return") return "return";
  if (variant.name === "UnshelveData") return "unshelve/unshelve discard";
  if (variant.name === "UnshelveDiscard") return "unshelve discard";
  if (variant.name === "UnshelveAsWord") return "unshelve as imm";
  if (variant.name === "UnshelveAsExtended") return "unshelve as ext";
  if (variant.name === "UnshelveAsData") return "unshelve as DP type";
  const base = ({
    "Merge only-or": "merge only-or",
    "Merge only-and": "merge only-and",
  })[section.name] ?? section.name.toLowerCase();
  if (["Handoff", "Consult"].includes(variant.name)) return `${base} full`;
  const branch = variant.name.match(/^(Handoff|Consult)(Eq|Ne|Lt|Gt|Le|Ge|True|False|Expr)?(?:Label)?$/);
  if (branch) {
    const relation = ({ Eq: "==", Ne: "!=", Lt: "<", Gt: ">", Le: "<=", Ge: ">=", True: "true", False: "false", Expr: "expr" })[branch[2]];
    const addressing = variant.name.endsWith("Label") ? "label" : "ext";
    return `${base} ${addressing}${relation ? ` ${relation}` : ""}`;
  }
  if (variant.name.endsWith("U7")) return `${base} u7`;
  if (variant.name.endsWith("I7")) return `${base} i7`;
  if (variant.name.endsWith("Bool")) return `${base} bool`;
  if (variant.name.endsWith("Char")) {
    const opcodeBase = section.name === "Shift" && variant.name.startsWith("ShiftRoll") ? `${base} roll` : base;
    return `${opcodeBase} char`;
  }
  if (variant.name.endsWith("Extended")) {
    return `${base} ext`;
  }
  if (variant.name.endsWith("Word")) return `${base} word`;
  if (variant.name.endsWith("Data")) return `${base} impl`;
  if (variant.name === "Settle") return `${base} impl`;
  const opcodeBase = section.name === "Shift" && variant.name.startsWith("ShiftRoll") ? `${base} roll` : base;
  if (variant.name.endsWith("RecordField")) return `${opcodeBase} record`;
  const mode = variantMode(variant);
  const modeSuffix = ({
    label: "label",
    immediate: "imm",
    implied: "impl",
  })[mode];
  if (["Halt", "Return"].includes(section.name)) return base;
  return modeSuffix ? `${opcodeBase} ${modeSuffix}` : opcodeBase;
}

const ARITHMETIC_SYSCALLS = [
  [80, "iadd", "Convert both operands to i14, add modulo 14 bits, and push i14."],
  [81, "uadd", "Convert both operands to u14, add modulo 14 bits, and push u14."],
  [82, "isub", "Convert both operands to i14, subtract modulo 14 bits, and push i14."],
  [83, "usub", "Convert both operands to u14, subtract modulo 14 bits, and push u14."],
  [84, "imul", "Convert both operands to i14, multiply modulo 14 bits, and push i14."],
  [85, "umul", "Convert both operands to u14, multiply modulo 14 bits, and push u14."],
  [86, "idiv", "Convert both operands to i14, divide toward zero, and push i14; zero divisor gives 0."],
  [87, "udiv", "Convert both operands to u14, divide, and push u14; zero divisor gives 0."],
  [88, "neg", "Negate a numeric operand and return the result with the operand's original type and width; integer results wrap at that width."],
  [109, "abs", "Take the absolute value of a numeric operand and return the result with the operand's original type and width."],
  [90, "isqr", "Convert the operand to i14, square modulo 14 bits, and push i14."],
  [91, "usqr", "Convert the operand to u14, square modulo 14 bits, and push u14."],
  [92, "imulshr", "Convert operands to i14, multiply, shift toward zero, and push i14."],
  [93, "umulshr", "Convert operands to u14, multiply and shift right logically, then push u14."],
  [94, "max", "Compare two numeric operands; integer pairs use common integer promotion. Push the larger value with the selected operand's type. Ties select the first operand."],
  [96, "min", "Compare two numeric operands; integer pairs use common integer promotion. Push the smaller value with the selected operand's type. Ties select the first operand."],
  [98, "isurplus", "Convert the data pointer value and operand to i14; store the signed high product half at the cursor."],
  [99, "usurplus", "Convert the data pointer value and operand to u14; store the unsigned high product half at the cursor."],
  [100, "sin", "Pop a u7 turn index (0–127) and push signed Q6 sine (-64..64); one turn spans 128 steps, with zero pointing right and increasing clockwise on screen."],
  [101, "cos", "Pop a u7 turn index (0–127) and push signed Q6 cosine (-64..64); one turn spans 128 steps, with zero pointing right and increasing clockwise on screen."],
  [105, "ilerp", "Shelve A (integer), B (integer), then t (f14); interpolate A + (B − A) × t, truncate toward zero, and push i14. t is not clamped."],
  [106, "ulerp", "Shelve A (integer), B (integer), then t (f14); interpolate A + (B − A) × t, truncate toward zero, and push u14. t is not clamped."],
  [108, "clamp", "Shelve value, lower bound, then upper bound. Return the selected numeric operand with its original type; if lower exceeds upper, return upper."],
];

/** Built-ins shared with the language server (ID → grammar name → effect). */
const DISPATCH_SYSCALLS = JSON.parse(readFileSync(join(root, "crates/host/src/syscall/builtin_syscalls.json"), "utf8"));

const SYSCALL_CATEGORY_ORDER = [
  "System", "Text I/O", "Diagnostic", "Floating point", "GPIO", "I²C", "SPI", "Timing", "Integer arithmetic",
];
const orderedSyscallCategories = () => [...DISPATCH_SYSCALLS].sort(
  (a, b) => SYSCALL_CATEGORY_ORDER.indexOf(a[0]) - SYSCALL_CATEGORY_ORDER.indexOf(b[0]),
);

const SYSCALL_STACK_SCHEMAS = {
  div: ["dividend (integer), divisor (integer)", "quotient (u14), remainder (u14; top)"],
  noop: ["—", "—"],
  sleep: ["duration (u14 milliseconds)", "—"],
  break: ["—", "—"],
  yield: ["—", "—"],
  spawn: ["&execution (u14), &stack (u14)", "coroutine ID (u7)"],
  join: ["coroutine ID (u7)", "—"],
  blit: ["—", "—"],
  setpxl: ["x (numeric), y (numeric)", "—"],
  getpxl: ["x (numeric), y (numeric)", "color (u7)"],
  cls: ["—", "—"],
  clscol: ["color (numeric)", "—"],
  ms: ["—", "milliseconds (four seven-bit cells)"],
  now: ["—", "seconds (four seven-bit cells)"],
  hms: ["—", "seconds, minutes, hours (BCD u7 each)"],
  drawtxt: ["x (numeric), y (numeric), &text (u14; 2 seven-bit cells)", "—"],
  drawtxtcol: ["x (numeric), y (numeric), &text (u14; 2 seven-bit cells), color (numeric)", "—"],
  vblnk: ["—", "—"],
  dtms: ["—", "elapsed milliseconds (u14; seven-bit cells)"],
  dt: ["—", "elapsed seconds (f14)"],
  isdown: ["button ID (u7)", "down (u7: 0 or 1)"],
  ispressed: ["button ID (u7)", "pressed (u7: 0 or 1)"],
  sound: ["voice (u7), waveform (u7), pitch index (u7), volume (u7), duration ms (u14)", "—"],
  silence: ["voice (u7)", "—"],
  drawrct: ["x0 (numeric), y0 (numeric), x1 (numeric), y1 (numeric)", "—"],
  drawrctcol: ["x0 (numeric), y0 (numeric), x1 (numeric), y1 (numeric), color (numeric)", "—"],
  drawrctfill: ["x0 (numeric), y0 (numeric), x1 (numeric), y1 (numeric)", "—"],
  drawrctcolfill: ["x0 (numeric), y0 (numeric), x1 (numeric), y1 (numeric), color (numeric)", "—"],
  drawcirc: ["x (numeric), y (numeric), radius (numeric)", "—"],
  drawcirccol: ["x (numeric), y (numeric), radius (numeric), color (numeric)", "—"],
  drawcircfill: ["x (numeric), y (numeric), radius (numeric)", "—"],
  drawcirccolfill: ["x (numeric), y (numeric), radius (numeric), color (numeric)", "—"],
  drawline: ["x0 (numeric), y0 (numeric), x1 (numeric), y1 (numeric)", "—"],
  drawlinecol: ["x0 (numeric), y0 (numeric), x1 (numeric), y1 (numeric), color (numeric)", "—"],
  rngseed: ["seed (active-width bytes)", "—"],
  rngnext: ["—", "random value (active-width bytes)"],
  rngrange: ["a (active-width bytes), b (active-width bytes)", "random value in [a, b) (active-width bytes)"],
  print: ["typed value", "—; formatted value written to output"],
  println: ["typed value", "—; formatted value written to output with a newline"],
  brief: ["—", "char"],
  peek: ["—", "char; remains available to brief"],
  flush: ["—", "—"],
  trace: ["—", "—; print call stack to host output"],
  type: ["typed value", "type-table index (type); original value remains on stack"],
  datatype: ["—", "data pointer type index (type)"],
  isinstance: ["type value under test, expected type value", "type value under test remains; bool (recursive type match; array lengths ignored)"],
  span: ["type value", "storage span (u14); type value remains on stack"],
  length: ["type value", "length (u14) or 1; type value remains on stack"],
  isnumeric: ["type value", "bool; type value remains on stack"],
  isstring: ["type value", "bool; type value remains on stack"],
  isbool: ["type value", "bool; type value remains on stack"],
  istype: ["type value", "bool; type value remains on stack"],
  isfloat: ["type value", "bool; type value remains on stack"],
  issigned: ["type value", "bool; type value remains on stack"],
  isunsigned: ["type value", "bool; type value remains on stack"],
  isint: ["type value", "bool; type value remains on stack"],
  ispointer: ["type value", "bool; type value remains on stack"],
  isrecord: ["type value", "bool; type value remains on stack"],
  isarray: ["type value", "bool; type value remains on stack"],
  ischar: ["type value", "bool; type value remains on stack"],
  islabel: ["type value", "bool; type value remains on stack"],
  gpioget: ["pin (u7)", "state (bool; low = false; high = true)"],
  gpioset: ["pin (u7), state (bool)", "—"],
  gpiorelease: ["pin (u7)", "—"],
  i2cselect: ["bus index (u14), device address (u7)", "—"],
  i2cread: ["—", "byte value (u14; 0 through 255)"],
  i2cwrite: ["byte value (u14; 0 through 255)", "—"],
  spiselect: ["device index (u14)", "—"],
  spitransfer: ["pointer to array of u14 bytes (0 through 255)", "—"],
  time: ["—", "Bcd record [second / minute / hour; each field BCD u7]"],
  millis: ["—", "low 14 bits (u14), high 14 bits (u14)"],
  iadd: ["X, Y (integer values)", "i14"],
  uadd: ["X, Y (integer values)", "u14"],
  isub: ["X, Y (integer values)", "i14"],
  usub: ["X, Y (integer values)", "u14"],
  imul: ["X, Y (integer values)", "i14"],
  umul: ["X, Y (integer values)", "u14"],
  idiv: ["X, Y (integer values)", "quotient (i14)"],
  udiv: ["X, Y (integer values)", "quotient (u14)"],
  neg: ["numeric value", "negated value (original type and width)"],
  abs: ["numeric value", "absolute value (original type and width)"],
  isqr: ["integer value", "i14"],
  usqr: ["integer value", "u14"],
  imulshr: ["X, Y, shift (integer values)", "i14"],
  umulshr: ["X, Y, shift (integer values)", "u14"],
  max: ["A, B (numeric values)", "larger operand (original type and width)"],
  min: ["A, B (numeric values)", "smaller operand (original type and width)"],
  clamp: ["value, lower bound, upper bound (numeric values)", "clamped operand (original type and width)"],
  isurplus: ["integer factor", "—; signed high product half stored as i14 at data pointer"],
  usurplus: ["integer factor", "—; unsigned high product half stored as u14 at data pointer"],
  sin: ["turn index (u7)", "sine (i14, Q6)"],
  cos: ["turn index (u7)", "cosine (i14, Q6)"],
  ilerp: ["A (integer), B (integer), t (f14)", "interpolated i14 (truncated toward zero)"],
  ulerp: ["A (integer), B (integer), t (f14)", "interpolated u14 (truncated toward zero)"],
  flerp: ["A (f14), B (f14), t (f14)", "interpolated f14"],
  fsqrt: ["numeric value", "square root (f14)"],
  ffloor: ["numeric value", "rounded down (f14)"],
  fceil: ["numeric value", "rounded up (f14)"],
  fmod: ["A, B (numeric values)", "remainder (f14)"],
  ffrom: ["numeric value", "f14 (2 seven-bit cells)"],
  ftou: ["f14", "U14 (2 seven-bit cells)"],
  ftoi: ["f14", "I14 (2 seven-bit cells)"],
  fcmp: ["X, Y (numeric values)", "I14 comparison code"],
  fadd: ["X, Y (numeric values)", "sum (f14)"],
  fsub: ["X, Y (numeric values)", "difference (f14)"],
  fmul: ["X, Y (numeric values)", "product (f14)"],
  fdiv: ["X, Y (numeric values)", "quotient (f14)"],
};

const SYSCALL_ICON_MARKS = {
  noop: "○", sleep: "…", break: "Ⅱ", spawn: "+", yield: "↻", join: "↳", blit: "↗",
  setpxl: "·", getpxl: "⌕", cls: "×", clscol: "×•",
  drawtxt: "T", drawtxtcol: "T•", vblnk: "∿",
  drawrct: "▱", drawrctcol: "▰", drawrctfill: "■", drawrctcolfill: "▣",
  drawcirc: "◯", drawcirccol: "◉", drawcircfill: "●", drawcirccolfill: "⊙",
  drawline: "╱", drawlinecol: "╳", ms: "ms", millis: "ms", now: "s", hms: "◷", time: "◷", dtms: "◴", dt: "◴",
  isdown: "↓", ispressed: "↯",
  sound: "♫", silence: "♪×",
  rngseed: "⚄", rngnext: "?",
  rngrange: "↔", print: "→", println: "↧", brief: "←", peek: "⌕", flush: "⇧", trace: "⋮", type: "T", datatype: "D?", isinstance: "is?", span: "#", length: "#[]", isnumeric: "123", isstring: "S", isbool: "b?", istype: "T?", isfloat: "f?", issigned: "i?", isunsigned: "u?", isint: "#?", ispointer: "*?", isrecord: "{}?", isarray: "[]?", ischar: "c?", islabel: "&?", gpioget: "GPIO?", gpioset: "GPIO!", gpiorelease: "GPIO↥", i2cselect: "I2C?", i2cread: "I2C↓", i2cwrite: "I2C↑", spiselect: "SPI?", spitransfer: "SPI↔",
  div: "÷r", iadd: "i+", uadd: "u+", isub: "i−", usub: "u−", imul: "i×", umul: "u×",
  idiv: "i÷", udiv: "u÷", neg: "±", abs: "|x|", isqr: "ix²", usqr: "ux²",
  imulshr: "i≫", umulshr: "u≫", max: "↑", min: "↓",
  isurplus: "i×H", usurplus: "u×H", sin: "sin", cos: "cos", ilerp: "i~", ulerp: "u~", flerp: "f~", clamp: "↔",
  ffrom: "→f", ftou: "f→u", ftoi: "f→i",
  fcmp: "f?", fadd: "f+", fsub: "f−", fmul: "f×", fdiv: "f÷",
  fsqrt: "√f", ffloor: "⌊f", fceil: "⌈f", fmod: "f%",
};

const PAIRED_INTEGER_SYSCALLS = new Set([
  "add", "sub", "mul", "div", "neg", "sqr", "mulshr", "surplus",
]);
const INTEGER_SYSCALL_SUMMARIES = {
  add: "Add two operands after converting both to signed or unsigned 14-bit integers; push the result in the matching type.",
  sub: "Subtract two operands after converting both to signed or unsigned 14-bit integers; push the result in the matching type.",
  mul: "Multiply two operands modulo 14 bits after converting both to signed or unsigned integers; push the matching type.",
  div: "Divide after converting both operands to signed or unsigned 14-bit integers; push the matching type. A zero divisor gives 0.",
  neg: "Negate a value modulo 14 bits after converting it to a signed or unsigned integer; push the matching type.",
  sqr: "Square a value modulo 14 bits after converting it to a signed or unsigned integer; push the matching type.",
  mulshr: "Multiply two operands, then shift after signed or unsigned conversion; push the matching 14-bit type.",
  surplus: "Multiply the data pointer value by the operand; store the signed or unsigned high product half at the cursor.",
};

function syscallDisplayEntries(calls) {
  const unsignedByName = new Map(calls.filter(([, name]) => name.startsWith("u")).map((entry) => [entry[1], entry]));
  const pairedUnsignedNames = new Set();
  const entries = [];
  for (const entry of calls) {
    const [id, name, effect] = entry;
    if (name.startsWith("i") && PAIRED_INTEGER_SYSCALLS.has(name.slice(1))) {
      const unsigned = unsignedByName.get(`u${name.slice(1)}`);
      if (unsigned) {
        pairedUnsignedNames.add(unsigned[1]);
        entries.push({
          ids: [id, unsigned[0]],
          names: [name, unsigned[1]],
          name: `i/u${name.slice(1)}`,
          effect: INTEGER_SYSCALL_SUMMARIES[name.slice(1)],
          signature: [name, `u${name.slice(1)}`].map((syscallName) => syscallSignature(syscallName)).join(" / "),
          schema: name === "isurplus"
            ? ["integer factor", "signed or unsigned high product half stored at data pointer (i14 / u14)"]
            : [SYSCALL_STACK_SCHEMAS[name][0], `${SYSCALL_STACK_SCHEMAS[name][1]} / ${SYSCALL_STACK_SCHEMAS[unsigned[1]][1]}`],
        });
        continue;
      }
    }
    if (!pairedUnsignedNames.has(name)) {
      entries.push({ ids: [id], names: [name], name, effect, schema: SYSCALL_STACK_SCHEMAS[name], signature: syscallSignature(name) });
    }
  }
  return entries.sort((a, b) => a.ids[0] - b.ids[0]);
}

const SYSCALL_ARGUMENT_DOCS = {
  noop: [], break: [], trace: [], brief: [], peek: [], flush: [], datatype: [], time: [], millis: [],
  print: [["any", "value", "Value to format. Multiple values are separated by spaces."]],
  println: [["any", "value", "Value to format before appending a newline."]],
  sleep: [["u14", "duration", "Number of milliseconds to delay execution."]],
  gpioget: [["u7", "pin", "GPIO pin number to read."]],
  gpioset: [["u7", "pin", "GPIO pin number to update."], ["bool", "state", "High or low output level."]],
  gpiorelease: [["u7", "pin", "GPIO pin to return to input mode."]],
  i2cselect: [["u14", "bus", "I²C bus index."], ["u7", "device_address", "Seven-bit device address on the selected bus."]],
  i2cread: [],
  i2cwrite: [["u14", "value", "Byte value from 0 through 255 to write."]],
  spiselect: [["u14", "device", "Configured SPI device index to select."]],
  spitransfer: [["u14*", "buffer", "Pointer to a u14 array of byte values; received bytes replace the transmitted values."]],
  type: [["any", "value", "Value whose runtime type is returned; the value stays on the stack."]],
  isinstance: [["type", "expected", "Type to compare against."], ["type", "value", "Type value whose represented type is checked."]],
  span: [["type", "value", "Type whose storage span is returned."]],
  length: [["type", "value", "Type whose array length is returned, or one for a non-array."]],
  isnumeric: [["type", "value", "Type value to inspect for an integer or floating-point type."]],
  isstring: [["type", "value", "Type value to inspect for an array of char."]],
  isbool: [["type", "value", "Type value to inspect for bool."]],
  istype: [["type", "value", "Type value to inspect for type."]],
  isfloat: [["type", "value", "Type value to inspect for f14."]],
  issigned: [["type", "value", "Type value to inspect for a signed integer type."]],
  isunsigned: [["type", "value", "Type value to inspect for an unsigned integer type."]],
  isint: [["type", "value", "Type value to inspect for an integer type."]],
  ispointer: [["type", "value", "Type value to inspect for a pointer type."]],
  isrecord: [["type", "value", "Type value to inspect for a record type."]],
  isarray: [["type", "value", "Type value to inspect for an array type."]],
  ischar: [["type", "value", "Type value to inspect for char."]],
  islabel: [["type", "value", "Type value to inspect for label."]],
  ffrom: [["numeric", "value", "Numeric value converted to f14."]],
  ftou: [["f14", "value", "Floating-point value converted to u14."]],
  ftoi: [["f14", "value", "Floating-point value converted to i14."]],
  fcmp: [["numeric", "left", "Left value to compare."], ["numeric", "right", "Right value to compare."]],
  fadd: [["numeric", "left", "Left value to add."], ["numeric", "right", "Right value to add."]],
  fsub: [["numeric", "left", "Value to subtract from."], ["numeric", "right", "Value to subtract."]],
  fmul: [["numeric", "left", "Left factor."], ["numeric", "right", "Right factor."]],
  fdiv: [["numeric", "dividend", "Value to divide."], ["numeric", "divisor", "Divisor; zero produces zero."]],
  flerp: [["f14", "start", "Starting value."], ["f14", "end", "Ending value."], ["f14", "amount", "Interpolation amount; values outside 0–1 extrapolate."]],
  fsqrt: [["numeric", "value", "Value whose square root is returned."]],
  ffloor: [["numeric", "value", "Value rounded down to an integer-valued f14."]],
  fceil: [["numeric", "value", "Value rounded up to an integer-valued f14."]],
  fmod: [["numeric", "dividend", "Value whose remainder is calculated."], ["numeric", "divisor", "Divisor for the remainder operation."]],
  div: [["integer", "dividend", "Integer value to divide."], ["integer", "divisor", "Divisor; zero produces quotient and remainder zero."]],
};

function syscallArguments(name) {
  const args = SYSCALL_ARGUMENT_DOCS[name];
  if (!args) throw new Error(`Missing argument documentation for syscall ${name}`);
  return args;
}

function syscallSignature(name) {
  const args = syscallArguments(name);
  const rendered = args.map(([type, argument]) => `${type} ${argument}`);
  if (["print", "println"].includes(name)) rendered.push("...");
  return `${name}(${rendered.join(", ")})`;
}

const syscallIconPath = (name) => `icons/syscalls/${name}.svg`;
function writeSyscallIcons() {
  const directory = join(root, "public/icons/syscalls");
  mkdirSync(directory, { recursive: true });
  for (const [, calls] of DISPATCH_SYSCALLS) for (const [id, name] of calls) {
    const mark = SYSCALL_ICON_MARKS[name];
    if (!mark) throw new Error(`Missing icon mark for syscall ${name}`);
    const fontSize = mark.startsWith("GPIO") || mark.startsWith("I2C") || mark.startsWith("SPI") ? 5 : mark.length > 1 ? 8 : 13;
    const svgMark = mark.replaceAll("&", "&amp;");
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><title>${name}</title><rect x="2" y="2" width="20" height="20" rx="2" fill="#f1ead8" stroke="#212530" stroke-width="1.5"/><path d="M3 6h18" stroke="#b23a20" stroke-width="1.5"/><text x="12" y="16.5" text-anchor="middle" fill="#212530" font-family="Arial, sans-serif" font-size="${fontSize}" font-weight="700">${svgMark}</text><circle cx="19" cy="19" r="2.2" fill="#f2c63d" stroke="#212530" stroke-width=".8"/><text x="19" y="20.3" text-anchor="middle" fill="#212530" font-family="Arial, sans-serif" font-size="3.2" font-weight="700">${id}</text></svg>\n`;
    writeFileSync(join(directory, `${name}.svg`), svg);
  }
}

function renderSyscallTable() {
  return `${orderedSyscallCategories().map(([category, calls]) =>
    `<h2 class="opcode-family" id="syscall-category-${slug(category)}">${escapeHtml(category)}</h2>${syscallDisplayEntries(calls).map(
      ({ ids, names, name, signature, effect }) => {
        const icon = `<span class="syscall-icon${names.length > 1 ? " syscall-icon-pair" : ""}" aria-hidden="true">${names.map((iconName) => `<img src="${escapeHtml(syscallIconPath(iconName))}" alt="">`).join("")}</span>`;
        const timeBits = name === "time" ? `<p class="description">The built-in Bcd record (host tag 12) has u7 fields in second, minute, hour layout order. Each field uses bits 6–4 for the BCD tens digit and bits 3–0 for the ones digit.</p><pre class="time-bits"><code>                high / tens  low / ones
bit position:      6 5 4  |  3 2 1 0
hour (HH):         H H H  |  H H H H
minute (MM):       M M M  |  M M M M
second (SS):       S S S  |  S S S S

23:45:59 example:
hour   23 = 0x23:  0 1 0  |  0 0 1 1
minute 45 = 0x45:  1 0 0  |  0 1 0 1
second 59 = 0x59:  1 0 1  |  1 0 0 1</code></pre>` : "";
        const args = syscallArguments(names[0]);
        const argumentList = args.length
          ? `<dl class="syscall-arguments">${args.map(([type, argument, description]) => `<div class="syscall-argument"><dt><code>${escapeHtml(type)} ${escapeHtml(argument)}</code></dt><dd>${escapeHtml(description)}</dd></div>`).join("")}</dl>`
          : "";
        return `<section class="opcode syscall-entry" id="syscall-${slug(name)}"><div class="opcode-title">${icon}<h2>${escapeHtml(name)}</h2><span class="syscall-number">ID ${ids.join(" / ")}</span></div><p class="description action-summary">${escapeHtml(effect)}</p><hr class="syscall-details-separator"><p class="syscall-signature"><code>${escapeHtml(signature)}</code></p>${argumentList}${timeBits}</section>`;
      },
    ).join("\n")}`,
  ).join("\n")}`;
}

function renderOpcodeMap() {
  const rows = Array.from({ length: 8 }, (_, high) => `<tr><th class="nibble">${high.toString(16).toUpperCase()}</th>${Array.from({ length: 16 }, (_, low) => {
    const code = high * 16 + low;
    const name = opcodes[code];
    if (!name) return `<td class="unassigned"></td>`;
    const section = sectionForVariant(name);
    if (!section) throw new Error(`No opcode section matches bytecode variant ${name}`);
    const label = opcodeMapLabel({ name, bytes: 0 }, section);
    return `<td class="assigned"><a class="opcode-map-link" href="#${slug(section.name)}" aria-label="${escapeHtml(label)}: ${escapeHtml(section.name)} section"><span>${escapeHtml(label)}</span></a></td>`;
  }).join("")}</tr>`).join("");
  return `<div class="opcode-map-scroll"><table class="opcode-map"><thead><tr><th class="corner">HI<br><small>LO NIBBLE →</small></th>${Array.from({ length: 16 }, (_, low) => `<th>${low.toString(16).toUpperCase()}</th>`).join("")}</tr></thead><tbody>${rows}</tbody></table></div>`;
}

const renderOpcodeSection = (entry) => `<section class="opcode" id="${slug(entry.name)}">
  <header class="opcode-title"><span class="opcode-icon" aria-hidden="true"><img src="${escapeHtml(instructionIcon(entry))}" alt=""></span><h2>${escapeHtml(entry.name)}</h2></header>
  <p class="description action-summary">${escapeHtml(entry.action)}</p>
${entry.detail ? `  <p class="description">${escapeHtml(entry.detail)}</p>` : ""}
${entry.detailExtra ? `  <p class="description">${escapeHtml(entry.detailExtra)}</p>` : ""}
${entry.warning ? `  <aside class="warning-note" role="note"><strong>Warning</strong><p>${escapeHtml(entry.warning.replace(/^Warning:\s*/, ""))}</p></aside>` : ""}
${JSON.stringify(entry.before) !== JSON.stringify(entry.after) ? `  <div class="examples"><div><h3>Before</h3>${renderCalendar(entry.before)}</div><div><h3>After</h3>${renderCalendar(entry.after)}</div></div>` : ""}
${JSON.stringify(entry.before) !== JSON.stringify(entry.after) ? `  <p class="trace"><strong>Trace</strong> ${escapeHtml(entry.state)}</p>` : ""}
  ${renderAddressingTable(entry)}
</section>`;
const opcodeSections = opcodeFamilies.map(([family, names]) => `<h2 class="opcode-family" id="${slug(family)}">${escapeHtml(family)}</h2>\n${names.map((name) => renderOpcodeSection(cards.find((entry) => entry.name === name))).join("\n")}`).join("\n");
const opcodeToc = `<nav class="opcode-toc" aria-label="Opcode sections"><table><thead><tr><th>Category</th><th>Opcodes</th></tr></thead><tbody>${opcodeFamilies.map(([family, names]) => `<tr><th scope="row"><a href="#${slug(family)}">${escapeHtml(family)}</a></th><td>${names.map((name) => `<a href="#${slug(name)}">${escapeHtml(name)}</a>`).join("<span class=\"opcode-toc-separator\"> · </span>")}</td></tr>`).join("")}</tbody></table></nav>`;
const syscallToc = `<nav class="opcode-toc" aria-label="System call categories"><table><thead><tr><th>Category</th><th>System calls</th></tr></thead><tbody>${orderedSyscallCategories().map(([category, calls]) => `<tr><th scope="row"><a href="#syscall-category-${slug(category)}">${escapeHtml(category)}</a></th><td>${syscallDisplayEntries(calls).map(({ name, signature }) => `<a href="#syscall-${slug(name)}">${escapeHtml(signature)}</a>`).join("<span class=\"opcode-toc-separator\"> · </span>")}</td></tr>`).join("")}</tbody></table></nav>`;
const documentToc = `<nav class="document-toc" aria-label="Table of contents"><h2>Contents</h2><ol><li><a href="#opcode-map">Opcode map</a></li><li><a href="#tiny-program">A tiny 9to5 program</a></li><li><a href="#data-types">Data types</a></li><li><a href="#address-forms">Address forms</a></li><li><a href="#compare-register">Compare register</a></li><li><a href="#opcodes">Opcodes</a><ol>${opcodeFamilies.map(([family]) => `<li><a href="#${slug(family)}">${escapeHtml(family)}</a></li>`).join("")}</ol></li><li><a href="#system-calls">System calls</a><ol>${orderedSyscallCategories().map(([category]) => `<li><a href="#syscall-category-${slug(category)}">${escapeHtml(category)}</a></li>`).join("")}</ol></li></ol></nav>`;

const generatedDate = new Date().toISOString().slice(0, 10);
const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>9to5 Instruction Set</title>
<link rel="preconnect" href="https://fonts.googleapis.com" />
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
<link href="https://fonts.googleapis.com/css2?family=Fraunces:opsz,wght@9..144,400..900&family=IBM+Plex+Mono:wght@400;500;600;700&display=swap" rel="stylesheet" />
<style>
@page{size:A4;margin:0}
:root{color-scheme:light;--paper:#eee4cc;--panel:#f8f1df;--ink:#302b24;--muted:#6d6250;--line:#c2b292;--accent:#a33a29;--active:#e6cf98;--empty:#f8f1e0;--font-display:'Fraunces',Georgia,serif;--font-mono:'IBM Plex Mono','Courier New',monospace}
*{box-sizing:border-box}body{margin:0;background:var(--paper);color:var(--ink);font:15px/1.55 var(--font-mono);-webkit-print-color-adjust:exact;print-color-adjust:exact}
main{max-width:1080px;margin:32px auto;padding:48px 56px 80px}header.hero{border-bottom:3px solid var(--ink);padding-bottom:14px;margin-bottom:22px}.kicker{color:var(--accent);font-size:.75rem;font-weight:800;letter-spacing:.12em;text-transform:uppercase}h1{font-size:clamp(2.2rem,6vw,4rem);line-height:1;margin:.25rem 0;color:var(--accent)}.subtitle{margin:0;color:var(--muted);font-size:.82rem;font-weight:700;letter-spacing:.08em;text-transform:uppercase}.hero-meta{display:flex;justify-content:space-between;align-items:center;gap:12px}.repo-link{display:inline-flex;align-items:center;gap:8px;color:var(--muted);font-size:.82rem;font-weight:700;letter-spacing:.08em;text-decoration:none}.repo-link svg{display:block;width:20px;height:20px;fill:currentColor}.repo-link:hover,.repo-link:focus-visible{color:var(--ink)}
.introduction{padding:18px 20px;background:#f8edc8;border-left:5px solid #e4bd45;margin-bottom:26px}.introduction h2,.opcode-index h2,.intro-section h2{font-size:1.05rem;margin:0 0 8px;color:var(--accent);text-transform:uppercase;letter-spacing:.04em}.introduction p{margin:.35rem 0}.opcode-index{margin:28px 0}.opcode-index h2{margin-bottom:10px}.opcode-map-scroll{overflow-x:auto}.opcode-map{width:100%;min-width:900px;border-collapse:collapse;table-layout:fixed;font-size:9px;line-height:1.15}.opcode-map th,.opcode-map td{border:1px solid var(--line);height:54px;padding:3px;text-align:left;vertical-align:top}.opcode-map thead th{height:24px;text-align:center;background:#e7dfca;font:700 10px var(--font-mono)}.opcode-map .corner{width:52px;text-align:left;font-size:9px}.opcode-map .corner small{font-size:7px}.opcode-map .nibble{width:25px;text-align:center;vertical-align:middle;background:#e7dfca;font:700 10px var(--font-mono)}.opcode-map td.assigned{background:var(--panel);padding:0}.opcode-map td.unassigned{background:#e9e2d2}.opcode-map-link{display:block;height:100%;min-height:52px;padding:3px;color:inherit;text-decoration:none}.opcode-map-link:hover,.opcode-map-link:focus-visible{background:#f8edc8;outline:2px solid var(--accent);outline-offset:-2px}.opcode-map td code{display:block;color:var(--accent);font:700 8px var(--font-mono);margin-bottom:3px}.opcode-map td span{display:block;overflow-wrap:anywhere;font:10px/1.1 var(--font-mono)}
.intro-section{margin:24px 0}.intro-section p{margin:.3rem 0}.intro-section .indexed-paths{margin-top:1em}.reference-note{color:var(--muted);font-size:.85rem}.opcode-map-notes{margin:.35rem 0;padding-left:1.25rem}.opcode-toc{margin:12px 0 22px}.opcode-toc table{width:100%;border-collapse:collapse;background:var(--panel);font-size:.86rem}.opcode-toc th,.opcode-toc td{border:1px solid var(--line);padding:6px 9px;text-align:left;vertical-align:top}.opcode-toc thead th{background:#e7dfca;font-size:.72rem;text-transform:uppercase;letter-spacing:.04em}.opcode-toc tbody th{width:20%;white-space:nowrap}.opcode-toc a{color:inherit;text-decoration:none}.opcode-toc a:hover,.opcode-toc a:focus-visible{color:var(--accent);text-decoration:underline}.opcode-toc-separator{color:var(--muted);padding:0 .18em}.document-toc{margin:14px 0 24px;padding:12px 18px;background:var(--panel);border-left:4px solid var(--accent)}.document-toc h2{margin:0 0 5px;font:800 .92rem var(--font-display);letter-spacing:.04em;text-transform:uppercase;color:var(--accent)}.document-toc ol{margin:0;padding-left:1.35rem}.document-toc li{margin:2px 0}.document-toc ol ol{padding-left:1.4rem;font-size:.92em}.document-toc a{color:inherit;text-decoration:none}.document-toc a:hover,.document-toc a:focus-visible{color:var(--accent);text-decoration:underline}.addressing-table-wrap{overflow-x:auto;margin:10px 0}.addressing-forms{width:100%;border-collapse:collapse;font-size:.85rem;background:var(--panel)}.addressing-forms th,.addressing-forms td{border:1px solid var(--line);padding:6px 9px;text-align:left;vertical-align:top}.addressing-forms thead th{background:#e7dfca}.addressing-forms td:first-child{white-space:nowrap;font-weight:700}.addressing-forms code{font:.82rem var(--font-mono)}
.program-example{display:grid;grid-template-columns:minmax(0,1.1fr) minmax(220px,.9fr);gap:14px;align-items:start;margin-top:10px;padding:14px 16px;background:var(--panel);border-left:4px solid var(--accent)}.program-example pre{margin:0;padding:12px;background:#f5f0e3;overflow-x:auto;font:.9rem/1.55 var(--font-mono)}.program-example p{margin:0}.program-example code{font:inherit}@media(max-width:650px){.program-example{grid-template-columns:1fr}}
.opcode{background:var(--panel);border-left:4px solid var(--accent);padding:14px 16px;margin:16px 0;break-inside:avoid}.opcode-family{margin:26px 0 8px;padding-bottom:5px;border-bottom:2px solid var(--accent);font:800 1rem var(--font-display);letter-spacing:.04em;text-transform:uppercase;color:var(--accent)}.opcode-title{display:flex;align-items:center;gap:9px}.opcode-title h2{font-size:1.25rem;margin:0}.opcode-icon img{display:block;width:32px;height:32px}.syntax{color:var(--accent);font:600 .9rem/1.4 var(--font-mono)}.description{margin:7px 0 9px}.action-summary{margin-bottom:2px}.warning-note{margin:10px 0;padding:10px 12px;background:#fff3cd;border:1px solid #e6b94a;border-left:5px solid #d99a00;border-radius:4px;color:#4a3900}.warning-note strong{display:block;margin-bottom:3px;text-transform:uppercase;font-size:.78rem;letter-spacing:.04em}.warning-note p{margin:0}.examples{display:grid;grid-template-columns:1fr 1fr;gap:12px}.examples>div{padding:8px;background:#f5f0e3}.examples h3{font-size:.72rem;letter-spacing:.08em;text-transform:uppercase;color:var(--muted);margin:0 0 5px}.examples>div:nth-child(2) h3{color:var(--accent)}.calendar{width:100%;border-collapse:collapse;table-layout:fixed;font:12px/1.1 var(--font-mono)}.calendar th,.calendar td{border:1px solid var(--line);height:20px;text-align:center;padding:2px}.calendar thead th,.calendar tbody th{background:#e7dfca;font-weight:600}.calendar th:first-child{width:56px;text-align:right;padding-right:5px}.calendar td.empty{background:var(--empty)}.calendar td.event{background:var(--active);color:var(--accent);font-weight:800}.variant-table-wrap{overflow-x:auto;margin-top:10px;border-top:1px solid var(--line);padding-top:12px}.syscall-table-wrap{border-top:0;padding-top:0;margin:8px 0 10px}.variants{width:100%;border-collapse:collapse;font-size:.8rem}.variants th,.variants td{border:1px solid var(--line);padding:5px 8px;text-align:left;vertical-align:top}.variants thead th{background:#e7dfca;font-size:.72rem;text-transform:uppercase;letter-spacing:.04em}.variants td code{font:inherit}.variants .opcode-number{font:700 .8rem var(--font-mono);color:var(--accent)}.syscalls td:first-child{width:3.5rem;text-align:right;font-variant-numeric:tabular-nums}.syscalls td:nth-child(2){white-space:nowrap}.trace{padding:0;margin:9px 0 0;font-size:.87rem}.trace strong{color:var(--accent);font-size:.72rem;letter-spacing:.07em;text-transform:uppercase}
footer{display:flex;justify-content:space-between;align-items:center;border-top:1px solid var(--line);margin-top:28px;padding-top:10px;color:var(--muted);font-size:.8rem}
.syscall-number{margin-left:auto;color:var(--muted);font:600 .78rem var(--font-mono);white-space:nowrap}.syscall-icon img{display:block;width:32px;height:32px}.syscall-icon-pair{display:flex;gap:2px}.syscall-icon-pair img{width:28px;height:28px}.syscall-entry .opcode-title h2{color:var(--ink);text-transform:none;letter-spacing:-0.01em}.syscall-entry .action-summary{margin-bottom:8px}.syscall-details-separator{border:0;border-top:1px solid var(--line);margin:10px 0 7px}.syscall-signature{display:block;margin:9px 0 8px;padding:8px 11px;border-left:3px solid var(--accent);overflow-x:auto}.syscall-signature code{color:var(--accent);font:600 .88rem/1.5 var(--font-mono);white-space:nowrap}.syscall-arguments{margin:0 0 10px}.syscall-argument{display:grid;grid-template-columns:minmax(150px,30%) minmax(0,1fr);gap:12px;padding:7px 9px;border-top:1px solid var(--line);align-items:start}.syscall-argument:last-child{border-bottom:1px solid var(--line)}.syscall-argument dt,.syscall-argument dd{margin:0}.syscall-argument dt code{font:.78rem var(--font-mono);color:var(--ink)}.syscall-argument dd{font-size:.83rem;color:var(--muted)}@media(max-width:560px){.syscall-argument{grid-template-columns:1fr;gap:3px}}
.time-bits{overflow-x:auto;margin:8px 0;padding:10px;background:var(--paper);font:.8rem/1.4 var(--font-mono)}
@media(max-width:650px){main{margin:12px;padding:28px 20px 48px}.examples{grid-template-columns:1fr}.opcode{padding:12px}.calendar th:first-child{width:52px}}
.calendar tr.disabled-slot th,.calendar td.disabled{background:repeating-linear-gradient(135deg,#ddd6c8,#ddd6c8 4px,#e8e2d6 4px,#e8e2d6 8px);color:#827b70;font-weight:700}
/* Match cheatsheet: Fraunces display + IBM Plex Mono body. */
body{font-family:var(--font-mono)}
h1,.introduction h2,.opcode-index h2,.intro-section h2,.opcode-title h2{font-family:var(--font-display);font-weight:800;letter-spacing:-0.01em}
.kicker,.subtitle,.repo-link{font-family:var(--font-display);font-weight:700}
body{background-color:#c9bea5;background-image:radial-gradient(ellipse at center,rgba(255,250,232,.55) 0%,rgba(216,202,171,.2) 64%,rgba(91,72,45,.18) 100%),url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 180 180'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.82' numOctaves='3' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)' opacity='.11'/%3E%3C/svg%3E");background-size:cover,180px 180px;background-attachment:fixed,fixed}
main{min-height:100vh;background:linear-gradient(90deg,rgba(139,104,54,.07),transparent 3.5%,transparent 96.5%,rgba(139,104,54,.055)),linear-gradient(180deg,rgba(255,252,238,.34),transparent 180px),var(--paper);border-left:1px solid rgba(118,91,55,.25);border-right:1px solid rgba(118,91,55,.2);box-shadow:0 0 24px rgba(54,42,28,.2)}
.opcode,.program-example,.examples>div{background-image:linear-gradient(145deg,rgba(255,255,255,.22),rgba(139,104,54,.025))}
@media print{
  html,body{height:100%;min-height:100%}
  body{padding:10mm 12mm;background:transparent;font-size:11px;line-height:1.4;-webkit-print-color-adjust:exact;print-color-adjust:exact}
  body::before{
    content:"";position:fixed;inset:0;z-index:-1;background-color:var(--paper);
    background-image:linear-gradient(180deg,rgba(255,252,238,.4),transparent 42%),url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 180 180'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.82' numOctaves='3' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)' opacity='.11'/%3E%3C/svg%3E");
    background-size:auto,180px 180px;-webkit-print-color-adjust:exact;print-color-adjust:exact
  }
  main{max-width:none;margin:0;padding:0;min-height:100%;background:transparent;border:0;box-shadow:none;position:relative}
  .kicker{font-size:.65rem}
  h1{font-size:1.85rem;margin:.15rem 0}
  .subtitle,.repo-link{font-size:.7rem}
  .repo-link svg{width:14px;height:14px}
  header.hero{padding-bottom:10px;margin-bottom:14px}
  .introduction{padding:10px 12px;margin-bottom:14px}
  .introduction h2,.opcode-index h2,.intro-section h2{font-size:.9rem}
  .intro-section{margin:14px 0}
  .reference-note{font-size:.75rem}
  .addressing-forms{font-size:.75rem}
  .addressing-forms th,.addressing-forms td{padding:4px 6px}
  .program-example{padding:10px 12px;gap:10px}
  .program-example pre{font-size:.78rem;padding:8px;line-height:1.4}
  .opcode{break-inside:avoid;margin:8px 0;padding:10px 12px}
  .opcode-title h2{font-size:1.05rem}
  .opcode-icon img{width:24px;height:24px}
  .syntax{font-size:.78rem}
  .description{margin:5px 0 7px}
  .examples{gap:8px}
  .examples>div{padding:6px}
  .examples h3{font-size:.65rem;margin:0 0 4px}
  .calendar{font-size:10px}
  .calendar th,.calendar td{height:16px}
  .variants{font-size:.7rem}
  .variants th,.variants td{padding:3px 6px}
  .trace{font-size:.75rem;margin:6px 0 0}
  footer{margin-top:16px;padding-top:8px;font-size:.7rem}
  .opcode-map{min-width:0;font-size:7.5px}
  .opcode-map th,.opcode-map td{height:38px;padding:2px}
  .opcode-map thead th,.opcode-map .nibble{font-size:8px;height:20px}
  .opcode-map td code{font-size:7px}
  .opcode-map td span{font-size:8px}
}
</style>
</head>
<body>
<main>
<header class="hero"><div class="kicker">The Bureau / Machine Reference</div><h1>9to5 Instruction Set</h1><div class="hero-meta"><p class="subtitle">Department of Scheduled Computation</p><a class="repo-link" href="https://github.com/Nauja/9to5" aria-label="Nauja/9to5 on GitHub"><span>Nauja/9to5</span><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 .9a11.1 11.1 0 0 0-3.51 21.63c.55.1.76-.24.76-.53v-2.08c-3.1.68-3.76-1.32-3.76-1.32-.5-1.3-1.24-1.65-1.24-1.65-1.01-.69.08-.68.08-.68 1.12.08 1.71 1.15 1.71 1.15 1 .1.77 2.53 3.4 1.77.1-.72.39-1.2.7-1.48-2.48-.28-5.09-1.24-5.09-5.51 0-1.22.44-2.21 1.15-2.99-.12-.28-.5-1.42.11-2.96 0 0 .94-.3 3.05 1.14a10.6 10.6 0 0 1 5.55 0c2.12-1.44 3.05-1.14 3.05-1.14.61 1.54.23 2.68.12 2.96.71.78 1.14 1.77 1.14 2.99 0 4.28-2.61 5.22-5.1 5.5.4.35.75 1.02.75 2.06V22c0 .3.2.64.76.53A11.1 11.1 0 0 0 12 .9Z"/></svg></a></div></header>
${documentToc}
<section class="opcode-index" id="opcode-map"><h2>Opcode map</h2>${renderOpcodeMap()}<p class="reference-note">Click an assigned cell to jump to its opcode section. Blank cells are unassigned.</p></section>
<section class="intro-section" id="tiny-program"><h2>A tiny 9to5 program</h2><p>A 9to5 program has a small header followed by calendar days, with instructions placed in working-hour slots. This example passes the character array’s address directly to <code>println</code>, which prints the zero-terminated string.</p><div class="program-example"><pre><code>${escapeHtml(helloProgramSource)}</code></pre><p>The header identifies the program. Day headers name calendar dates and optional labels such as <code>Print</code>. Each indented line schedules one instruction at that working hour. The <code>Message</code> label stores the text as a character array.</p></div></section>
<section class="intro-section" id="data-types"><h2>Data types</h2><p>Labels declare typed values stored in consecutive calendar days. Scalar widths count seven-bit cells, and wider or composite values occupy the number of days needed for their representation.</p>
<div class="addressing-table-wrap"><table class="addressing-forms"><thead><tr><th>Type</th><th>Representation</th><th>Storage</th></tr></thead><tbody>
<tr><td><code>bool</code>, <code>char</code>, <code>u7</code>, <code>i7</code></td><td>Boolean, character, unsigned or signed 7-bit integer</td><td>1 calendar day each</td></tr>
<tr><td><code>u14</code>, <code>i14</code>, <code>f14</code>, <code>type</code></td><td>Unsigned or signed 14-bit integer, 14-bit float, or U14 type-table index</td><td>2 calendar days each</td></tr>
<tr><td><code>label</code></td><td>14-bit calendar-day address</td><td>2 calendar days</td></tr>
<tr><td><code>bool[N]</code>, <code>char[N]</code>, <code>u7[N]</code>, <code>i7[N]</code>, <code>u14[N]</code>, <code>i14[N]</code>, <code>type[N]</code></td><td>Contiguous array of <code>N</code> elements; quoted character-array initializers include a zero terminator</td><td>Element storage multiplied by <code>N</code></td></tr>
<tr><td><code>record Name</code>, <code>Name[N]</code></td><td>User-defined fields laid out in declaration order; optionally an array of records</td><td>Sum of field storage; record arrays repeat that span per element</td></tr>
<tr><td><code>T*</code></td><td>Typed pointer to a value of type <code>T</code></td><td>2 calendar days for its 14-bit address</td></tr>
</tbody></table></div>
<p class="reference-note">The type appears before a label or record field. For example, <code>u14 Count</code>, <code>char Letter</code>, <code>char[32] Message</code>, or <code>Point position</code>. Quoted string initializers are character-array data, not a separate type. Composite types use their declared lengths and fields to determine their span.</p></section>
<section class="intro-section" id="address-forms"><h2>Address forms</h2>
<p>Address forms tell an opcode how to find the calendar day or slot it reads, writes, or branches to. The form is part of the opcode: the bytecode does not carry a generic address object. As in a CPU instruction-set chart, each form describes the operand and how to resolve it; 9to5's operands refer to dates and labels rather than memory registers.</p>
<div class="addressing-table-wrap"><table class="addressing-forms"><thead><tr><th>Form</th><th>Example</th><th>Operand (bytes)</th><th>Resolution</th></tr></thead><tbody>
    <tr><td>label</td><td><code>Loop</code><br><code>Lib.Label</code></td><td>A compact label opcode carries a U7 label index directly; larger indices use a word opcode and a following U14 program word.</td><td>The machine resolves the label through the shared table to its schedule and day.</td></tr>
    <tr><td>record path</td><td><code>Loop[1]</code><br><code>Buffer[Offset]</code><br><code>Point.x</code><br><code>Points[1].x</code><br><code>State.position.x</code><br><code>State.node-&gt;position.x</code></td><td><code>LabelBase</code> (2 bytes) + variable-length path steps in the instruction program.</td><td>Bracket indices and fields are resolved in sequence. <code>-&gt;</code> reads a typed U14 day address from a pointer and continues at that target. Path steps follow the bytecode entry, so a chained path still uses one opcode and does not enlarge the fixed-size <code>Bytecode</code> value.</td></tr>
    <tr><td>reference</td><td><code>&amp;Label</code><br><code>&amp;World.point.x</code><br><code>&amp;Cursor-&gt;field</code></td><td><code>RecordField</code> plus a terminal reference path step.</td><td>Resolve the whole path, then return the reached day number as a U14 value. Pointer labels use typed forms such as <code>u7* Cursor</code>; each occupies two calendar days.</td></tr>
</tbody></table></div>
<p class="reference-note">In the opcode tables, <strong>implied</strong> means no operand; <strong>character</strong> is a character literal; <strong>word</strong> is a literal value encoded in the instruction stream; and <strong>label</strong> names a label directly. <strong>Compact label</strong> is a branch form that stores a small label index in the opcode. <strong>Record path</strong> (also shown as <strong>record field</strong>) selects a field or indexed value through a label; record-array rows distinguish a literal index from an index read from another label.</p>

<p class="indexed-paths"><strong>Indexed paths.</strong> A plain <code>Label</code> uses the compact label opcode. Add brackets or a field to select an element or record field, for example <code>Buffer[2]</code> or <code>Point.x</code>; the SCK stores those path steps in the instruction program. A bracketed label such as <code>Buffer[Offset]</code> reads the index from that label. Pointer traversal uses <code>-&gt;</code>, and a leading <code>&amp;</code> requests the final path's day number.</p>
<p><strong>Type overrides.</strong> Append <code>as u14</code> or another record-field type to a record path to interpret the reached cells as that type without converting them. Parenthesize an override to continue through its type, for example <code>(Data.value as Point).x as u14</code>.</p>
<p><strong>Word values.</strong> A <code>Word</code> opcode tags the following program word as <code>U14</code>, <code>I14</code>, <code>F14</code>, a label index, or a type-table index. Boolean, character, unsigned seven-bit, and signed seven-bit values use their dedicated <code>Bool</code>, <code>Char</code>, <code>U7</code>, and <code>I7</code> opcode variants.</p>
<p class="reference-note">Label bases store a 14-bit label-table index in two bytes. Byte counts are minimum instruction sizes and exclude source-map metadata: compact instructions use 2 bytes, word instructions use 4, and extended instructions use at least 6, with additional record-path steps increasing the size.</p>
</section>
<section class="intro-section" id="compare-register"><h2>Compare register</h2><p><code>compare</code> saves an operand as a signed 32-bit value together with its <code>LabelKind</code>. Relational handoff, consult, return, and halt conditions can compare the current data pointer value against that saved value or include an inline value/address, such as <code>if == 0</code> or <code>if != Limit</code>. An inline condition is stored in the next instruction stream word and saves its resolved value and type for a following relational control-flow instruction. The <code>true</code> and <code>false</code> conditions directly test whether the current value is nonzero or zero. The compare register is saved and restored across consult/return.</p></section>
<section class="intro-section" id="opcodes"><h2>Opcodes</h2></section>
${opcodeToc}
${opcodeSections}
<section class="intro-section" id="system-calls"><h2>System calls</h2><p>The runtime provides reserved system, text I/O, diagnostic, GPIO, I²C, SPI, timing, floating-point, and integer-arithmetic syscalls. A syscall is called with parentheses, for example <code>println('H')</code> or <code>noop()</code>; the runtime shelves inline arguments before host dispatch. GPIO, I²C, and SPI calls require host support.</p>${syscallToc}${renderSyscallTable()}</section>
<footer><span>9to5 / Instruction Set</span><time datetime="${generatedDate}">${generatedDate}</time></footer>
</main></body></html>`;

writeSyscallIcons();
const out = join(root, "public/9to5_instruction_set.html");
writeFileSync(out, html);
console.log(`wrote ${out} (${(Buffer.byteLength(html) / 1024).toFixed(0)} KB)`);
