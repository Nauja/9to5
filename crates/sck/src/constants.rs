//! Source constants are evaluated before labels or calendar storage are allocated.
use super::*;
use nineto5_ast::{AddressExpr, Instruction, RecordPathStep};

impl Compiler {
    pub(crate) fn fold_constants(
        &mut self,
        sources: &mut [SourceSchedule],
        source_texts: &[&str],
    ) -> Result<()> {
        let mut declarations = HashMap::new();
        for schedule in sources.iter() {
            for entry in &schedule.body.entries {
                if entry.is_const {
                    ensure!(
                        entry.slots.is_empty(),
                        "const labels cannot contain instructions"
                    );
                    let name = entry.label.as_ref().context("const requires a name")?;
                    let key = format!("{}.{}", schedule.header.name, name);
                    ensure!(
                        declarations
                            .insert(key.clone(), (schedule.header.name.clone(), entry.clone()))
                            .is_none(),
                        "duplicate const {key}"
                    );
                }
            }
        }
        // Host consts remain available across incremental schedule additions.
        for (qualified, entry) in &self.host_labels {
            if entry.is_const && self.attached_host_labels.contains(qualified) {
                let label = qualified
                    .split_once('.')
                    .map_or(qualified.as_str(), |(_, label)| label);
                let owner = self
                    .host_label_owners
                    .get(qualified)
                    .cloned()
                    .or_else(|| qualified.split_once('.').map(|(owner, _)| owner.to_owned()));
                if let Some(owner) = owner {
                    declarations
                        .entry(format!("{owner}.{label}"))
                        .or_insert_with(|| (owner, entry.clone()));
                }
            }
        }
        let mut values = HashMap::new();
        let mut active = BTreeSet::new();
        for key in declarations.keys() {
            if let Err(error) = self.eval_constant(key, &declarations, &mut values, &mut active) {
                let (owner, entry) = &declarations[key];
                let source = sources
                    .iter()
                    .position(|schedule| schedule.header.name == *owner)
                    .and_then(|index| source_texts.get(index))
                    .copied()
                    .unwrap_or("");
                let location =
                    source_location_for_value_label(source, entry.label.as_deref().unwrap());
                self.constant_diagnostic(
                    owner,
                    source,
                    location.map(|(line, column, length, _)| (line, column, length)),
                    error,
                );
                active.clear();
            }
        }
        self.fail_on_compile_diagnostics()?;
        for (schedule, source) in sources.iter_mut().zip(source_texts) {
            let owner = schedule.header.name.clone();
            let mut cursor = 0;
            for entry in &mut schedule.body.entries {
                if let Some(value) = &mut entry.value {
                    let mut tree = serde_json::to_value(&*value)?;
                    match self.fold_constant_tree(
                        &owner,
                        &mut tree,
                        &declarations,
                        &mut values,
                        &mut active,
                    ) {
                        Ok(()) => *value = serde_json::from_value(tree)?,
                        Err(error) => {
                            let location = entry
                                .label
                                .as_deref()
                                .and_then(|name| source_location_for_value_label(source, name));
                            self.constant_diagnostic(
                                &owner,
                                source,
                                location.map(|(line, column, length, _)| (line, column, length)),
                                error,
                            );
                        }
                    }
                }
                for slot in &mut entry.slots {
                    let location = source_location_for_instruction(source, &mut cursor, &slot.raw);
                    let mut tree = serde_json::to_value(&slot.instruction)?;
                    match self.fold_constant_tree(
                        &owner,
                        &mut tree,
                        &declarations,
                        &mut values,
                        &mut active,
                    ) {
                        Ok(()) => slot.instruction = serde_json::from_value(tree)?,
                        Err(error) => self.constant_diagnostic(&owner, source, location, error),
                    }
                }
            }
            schedule.body.entries.retain(|entry| !entry.is_const);
        }
        self.fail_on_compile_diagnostics()?;
        Ok(())
    }

    fn constant_diagnostic(
        &mut self,
        owner: &str,
        source: &str,
        location: Option<(usize, usize, usize)>,
        error: anyhow::Error,
    ) {
        let (line, column, length) = location.unwrap_or((1, 1, 1));
        let source_line = source
            .lines()
            .nth(line.saturating_sub(1))
            .unwrap_or("")
            .to_owned();
        self.compile_diagnostics.push(crate::CompileDiagnostic {
            schedule: owner.to_owned(),
            location: nineto5_lang::SourceMapInstruction {
                raw: source_line.trim().to_owned(),
                line_no: line as u32,
                column: column as u32,
                length: length as u32,
                source_day: 0,
            },
            source_line,
            message: format!("{error:#}"),
        });
    }

    fn eval_constant(
        &mut self,
        key: &str,
        declarations: &HashMap<String, (String, nineto5_ast::SourceScheduleEntry)>,
        values: &mut HashMap<String, (TypeExpr, Vec<u8>)>,
        active: &mut BTreeSet<String>,
    ) -> Result<(TypeExpr, Vec<u8>)> {
        if let Some(value) = values.get(key) {
            return Ok(value.clone());
        }
        ensure!(
            active.insert(key.to_owned()),
            "cyclic const initializer involving {key}"
        );
        let (owner, entry) = declarations.get(key).context("unknown const")?;
        let mut entry = entry.clone();
        let mut tree = serde_json::to_value(
            entry
                .value
                .as_ref()
                .context("const requires an initializer")?,
        )?;
        self.fold_constant_tree(owner, &mut tree, declarations, values, active)?;
        ensure!(
            !contains_runtime_value(&tree),
            "const initializer depends on runtime data"
        );
        entry.value = Some(serde_json::from_value(tree)?);
        let kind = self.source_entry_kind(owner, &entry)?;
        let bytes = self.header_entry_value_bytes(owner, &entry, entry.value.as_ref().unwrap())?;
        ensure!(
            bytes.len() <= usize::from(label_storage_span(&kind, &self.record_types)?),
            "const initializer exceeds declared size"
        );
        let mut bytes = bytes;
        bytes.resize(
            usize::from(label_storage_span(&kind, &self.record_types)?),
            0,
        );
        let result = (kind, bytes);
        active.remove(key);
        values.insert(key.to_owned(), result.clone());
        Ok(result)
    }

    fn constant_address(
        &mut self,
        owner: &str,
        address: &AddressExpr,
        declarations: &HashMap<String, (String, nineto5_ast::SourceScheduleEntry)>,
        values: &mut HashMap<String, (TypeExpr, Vec<u8>)>,
        active: &mut BTreeSet<String>,
    ) -> Result<Option<ValueExpr>> {
        let base = match address {
            AddressExpr::Label { base, .. } | AddressExpr::RecordPath { base, .. } => base,
        };
        let key = format!("{}.{}", base.lib.as_deref().unwrap_or(owner), base.name);
        let key = if declarations.contains_key(&key) {
            key
        } else {
            let candidate = declarations.keys().find(|key| {
                key.ends_with(&format!(".{}", base.name))
                    && self.is_global_label(key.split_once('.').unwrap().0, &base.name)
            });
            match candidate {
                Some(key) if base.lib.is_none() => key.clone(),
                _ => return Ok(None),
            }
        };
        let (mut kind, bytes) = self.eval_constant(&key, declarations, values, active)?;
        let mut offset = 0usize;
        match address {
            AddressExpr::Label { offset: None, .. } => {}
            AddressExpr::Label {
                offset: Some(_), ..
            } => anyhow::bail!("const labels do not have calendar addresses"),
            AddressExpr::RecordPath { steps, .. } => {
                for step in steps {
                    match step {
                        RecordPathStep::Field(name) => {
                            let id = kind
                                .record_id()
                                .context("const field access requires a record")?;
                            let field = self.record_types[id as usize]
                                .fields
                                .iter()
                                .find(|f| f.name == *name)
                                .with_context(|| format!("unknown const field {name}"))?;
                            offset += usize::from(field.offset);
                            kind = field.kind.clone();
                        }
                        RecordPathStep::Index(index) => {
                            let mut tree = serde_json::to_value(&index.value)?;
                            self.fold_constant_tree(
                                owner,
                                &mut tree,
                                declarations,
                                values,
                                active,
                            )?;
                            let expression: ValueExpr = serde_json::from_value(tree)?;
                            ensure!(
                                !contains_runtime_value(&serde_json::to_value(&expression)?),
                                "const array index must be constant"
                            );
                            let value = self.resolve_header_expression(owner, &expression)?;
                            let count = header_value_integer(&value)?.1 as usize;
                            ensure!(
                                count
                                    < usize::from(
                                        kind.array_count()
                                            .context("const index requires an array")?
                                    ),
                                "const array index out of bounds"
                            );
                            kind = kind.array_elem().context("const index requires an array")?;
                            offset +=
                                count * usize::from(label_storage_span(&kind, &self.record_types)?);
                        }
                        _ => anyhow::bail!(
                            "const paths cannot dereference pointers or reinterpret types"
                        ),
                    }
                }
            }
        }
        let data = bytes.get(offset..).context("const access out of bounds")?;
        let low = *data.first().context("empty const value")?;
        let bits = u16::from(low) | (u16::from(*data.get(1).unwrap_or(&0)) << 7);
        Ok(Some(match kind {
            TypeExpr::Bool => ValueExpr::Bool(low != 0),
            TypeExpr::Char => ValueExpr::Char(low),
            TypeExpr::U7 => ValueExpr::Int(u16::from(low)),
            TypeExpr::U14 | TypeExpr::Type | TypeExpr::Label => ValueExpr::Int(bits),
            TypeExpr::F14 => ValueExpr::Float(nineto5_core::f14::from_bits(bits)),
            TypeExpr::I7 => ValueExpr::SignedInt(if low & 64 != 0 { i16::from(low) - 128 } else { i16::from(low) }),
            TypeExpr::I14 => ValueExpr::SignedInt(if bits & 8192 != 0 { bits as i16 - 16384 } else { bits as i16 }),
            _ => anyhow::bail!("const arrays and records cannot be used directly as scalar values; select an element or field"),
        }))
    }

    fn fold_constant_tree(
        &mut self,
        owner: &str,
        tree: &mut serde_json::Value,
        declarations: &HashMap<String, (String, nineto5_ast::SourceScheduleEntry)>,
        values: &mut HashMap<String, (TypeExpr, Vec<u8>)>,
        active: &mut BTreeSet<String>,
    ) -> Result<()> {
        if let Some(object) = tree.as_object_mut() {
            // Syscall calls keep address arguments in a separate AST variant
            // from ordinary values. Fold const label paths here as well, so
            // `println(Configuration.answer)` becomes a literal argument
            // before the compiler tries to resolve a runtime record label.
            if let Some(call) = object.get_mut("DispatchCall") {
                if let Some(arguments) = call
                    .as_object_mut()
                    .and_then(|call| call.get_mut("args"))
                    .and_then(serde_json::Value::as_array_mut)
                {
                    for argument in arguments {
                        let Some(address_value) = argument
                            .as_object()
                            .and_then(|argument| argument.get("Address"))
                            .cloned()
                        else {
                            continue;
                        };
                        let address: AddressExpr = serde_json::from_value(address_value)?;
                        if let Some(value) =
                            self.constant_address(owner, &address, declarations, values, active)?
                        {
                            *argument =
                                serde_json::to_value(nineto5_ast::SyscallArgument::Value(value))?;
                        }
                    }
                }
            }
            for variant in ["TypeOf", "SpanOf", "LengthOf"] {
                if let Some(name) = object.get(variant).and_then(|v| v.as_str()) {
                    let key = if name.contains('.') {
                        name.to_owned()
                    } else {
                        format!("{owner}.{name}")
                    };
                    if declarations.contains_key(&key) {
                        let (kind, _) = self.eval_constant(&key, declarations, values, active)?;
                        let value = match variant {
                            "TypeOf" => self.intern_kind(kind)?,
                            "SpanOf" => label_storage_span(&kind, &self.record_types)?,
                            _ => kind.array_count().unwrap_or(1),
                        };
                        *tree = serde_json::to_value(ValueExpr::Int(value))?;
                        return Ok(());
                    }
                }
            }
            for (variant, field) in [
                ("ShelveAddress", "at"),
                ("BookAddress", "at"),
                ("AddrValue", "addr"),
            ] {
                if let Some(address) = object.get(variant).and_then(|v| v.get(field)) {
                    let address: AddressExpr = serde_json::from_value(address.clone())?;
                    if let Some(value) =
                        self.constant_address(owner, &address, declarations, values, active)?
                    {
                        *tree = match variant {
                            "ShelveAddress" => {
                                serde_json::to_value(Instruction::ShelveValue { value })?
                            }
                            "BookAddress" => {
                                serde_json::to_value(Instruction::BookValue { value })?
                            }
                            _ => serde_json::to_value(value)?,
                        };
                        return Ok(());
                    }
                }
            }
        }
        match tree {
            serde_json::Value::Object(object) => {
                for value in object.values_mut() {
                    self.fold_constant_tree(owner, value, declarations, values, active)?;
                }
            }
            serde_json::Value::Array(array) => {
                for value in array {
                    self.fold_constant_tree(owner, value, declarations, values, active)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn contains_runtime_value(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(object) => {
            object.contains_key("AddrValue") || object.values().any(contains_runtime_value)
        }
        serde_json::Value::Array(array) => array.iter().any(contains_runtime_value),
        _ => false,
    }
}
