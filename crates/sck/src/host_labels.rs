//! Host declarations attached to schedules when their source is loaded.
use super::*;
use nineto5_ast::{DayRef, SourceScheduleEntry};

/// Visibility and storage modifiers for a host-provided value label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelModifier {
    /// Substitute the value at compile time and allocate no runtime storage.
    Const,
}

impl Compiler {
    /// Declare a value label before loading its owning schedule.
    ///
    /// A bare `name` declares a global label; `ScheduleName.LabelName` declares
    /// a label private to that schedule. The type is inferred
    /// from `value`: U14 declares u14, String declares a character array, and
    /// Record carries its type name. Array elements must have the same type.
    /// Runtime indexes are assigned automatically or through `set_label_indexes`.
    /// The owning schedule must be compiled before finalizing the package.
    pub fn register_label(
        &mut self,
        name: impl Into<String>,
        value: HeaderValue,
        modifiers: &[LabelModifier],
    ) -> Result<()> {
        let name = name.into();
        let (schedule, label) = match name.split_once('.') {
            Some((schedule, label)) => {
                validate_schedule_name(schedule)?;
                (Some(schedule), label)
            }
            None => (None, name.as_str()),
        };
        ensure!(
            nineto5_ast::parser::is_label_name(label),
            "invalid host label name {name:?}"
        );
        ensure!(
            schedule.is_none_or(|schedule| !self.has_schedule(schedule)),
            "register host label {name} before loading its schedule"
        );
        ensure!(
            !self
                .host_labels
                .iter()
                .any(|(registered, _)| registered == &name),
            "duplicate host label {name}"
        );
        let kind = inferred_host_label_type(&value)?;
        let entry = SourceScheduleEntry {
            leading_comment: None,
            day: DayRef::Next,
            label: Some(label.to_owned()),
            declared_kind: Some(kind),
            is_const: modifiers.contains(&LabelModifier::Const),
            slots: Vec::new(),
            value: Some(value),
            trailing_comment: None,
        };
        if schedule.is_none() {
            self.host_global_labels.insert(name.clone());
        }
        self.host_labels.push((name, entry));
        Ok(())
    }

    pub(crate) fn is_global_label(&self, schedule: &str, name: &str) -> bool {
        self.global_schedules.contains(schedule) || self.host_global_labels.contains(name)
    }

    pub(crate) fn attach_host_labels(&mut self, schedule: &mut SourceSchedule) -> Result<()> {
        let owner = &schedule.header.name;
        for (qualified, entry) in &self.host_labels {
            let (schedule_name, label) = qualified
                .split_once('.')
                .map_or((None, qualified.as_str()), |(schedule, label)| {
                    (Some(schedule), label)
                });
            if schedule_name.is_some_and(|schedule| schedule != owner)
                || (schedule_name.is_none() && self.attached_host_labels.contains(qualified))
            {
                continue;
            }
            ensure!(
                !schedule
                    .body
                    .entries
                    .iter()
                    .any(|entry| entry.label.as_deref() == Some(label)),
                "duplicate label {qualified}: declared by host and source"
            );
            schedule.body.entries.push(entry.clone());
            self.attached_host_labels.insert(qualified.clone());
            self.host_label_owners
                .insert(qualified.clone(), owner.clone());
        }
        for entry in &schedule.body.entries {
            if let Some(label) = &entry.label {
                ensure!(
                    !self.host_global_labels.contains(label)
                        || self.attached_host_labels.contains(label),
                    "cannot define label {owner}.{label}: {label} is already globally defined"
                );
            }
        }
        Ok(())
    }

    pub(crate) fn validate_host_labels(&self) -> Result<()> {
        for (name, _) in &self.host_labels {
            ensure!(
                self.attached_host_labels.contains(name),
                "host label {name} belongs to a schedule that was never compiled"
            );
        }
        Ok(())
    }
}

/// Preserve the initializer's type rather than selecting a default width for
/// arrays. This also handles record names that will be defined by future source.
fn inferred_host_label_type(value: &HeaderValue) -> Result<String> {
    fn array(element: String, len: usize) -> Result<String> {
        ensure!(
            (1..=usize::from(U14_MAX)).contains(&len),
            "host array length must be in 1..=16383"
        );
        Ok(format!("{element}[{len}]"))
    }
    Ok(match value {
        HeaderValue::Bool(_) => "bool".to_owned(),
        HeaderValue::Char(_) => "char".to_owned(),
        HeaderValue::U7(_) => "u7".to_owned(),
        HeaderValue::I7(_) => "i7".to_owned(),
        HeaderValue::U14(_) => "u14".to_owned(),
        HeaderValue::I14(_) => "i14".to_owned(),
        HeaderValue::F14(_) => "f14".to_owned(),
        HeaderValue::String(_) => array(
            "char".to_owned(),
            header_value_bytes(value, true, &[])?.len(),
        )?,
        HeaderValue::Record { name, .. } => name.clone(),
        HeaderValue::ArrayRecord { name, len } => array(name.clone(), *len as usize)?,
        HeaderValue::Array { value, len } => {
            array(inferred_host_label_type(value)?, *len as usize)?
        }
        HeaderValue::ArrayValues(values) => {
            let first = values
                .first()
                .context("cannot infer the type of an empty host array")?;
            let element = inferred_host_label_type(first)?;
            for value in &values[1..] {
                ensure!(
                    inferred_host_label_type(value)? == element,
                    "host array elements must have the same type"
                );
            }
            array(element, values.len())?
        }
        HeaderValue::Expression(expression) => {
            match value_expr_kind(expression).context("cannot infer host label expression type")? {
                TypeExpr::Bool => "bool",
                TypeExpr::Char => "char",
                TypeExpr::U7 => "u7",
                TypeExpr::I7 => "i7",
                TypeExpr::U14 => "u14",
                TypeExpr::I14 => "i14",
                TypeExpr::F14 => "f14",
                TypeExpr::Type => "type",
                _ => anyhow::bail!("cannot infer host label expression type"),
            }
            .to_owned()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nineto5_lang::{
        CalendarTypeDescriptor as T, Machine, MachineOptions, MachineStatus, Memory,
    };
    use std::collections::BTreeMap;

    fn compiler(source: &str, dependencies: BTreeMap<String, String>) -> Compiler {
        Compiler::builder()
            .builtin_types(vec![
                T::Label,
                T::Bool,
                T::Char,
                T::U7,
                T::I7,
                T::U14,
                T::I14,
                T::F14,
                T::Type,
            ])
            .packer(Box::new(MemPacker::new(source, dependencies)))
            .build()
            .unwrap()
    }

    fn run(package: Package) -> Machine<Package> {
        let mut machine = Machine::from_bytecode_calendar(package, MachineOptions);
        for _ in 0..100 {
            if machine.status == MachineStatus::Halted {
                return machine;
            }
            machine.step();
        }
        panic!("program did not halt");
    }

    #[test]
    fn future_schedule_labels_support_values_consts_records_and_pinned_indexes() {
        let source = "name: Main\n---\nrecord Settings:\n  u14 answer\nMon 30 Nov 2026 Start:\n  on Output\n  book Input\n  shelve Message[1]\n  on Letter\n  unshelve\n  on Output\n  book Configuration.answer\n  halt\n";
        let mut compiler = compiler(source, BTreeMap::new());
        compiler
            .set_label_indexes(HashMap::from([
                ("Main.Input".to_owned(), 2),
                ("Main.Output".to_owned(), 0),
            ]))
            .unwrap();
        for (name, value, modifiers) in [
            ("Main.Input", HeaderValue::U14(1234), vec![]),
            ("Main.Output", HeaderValue::U14(0), vec![]),
            ("Main.Letter", HeaderValue::Char(0), vec![]),
            (
                "Main.Message",
                HeaderValue::String("hello".to_owned()),
                vec![LabelModifier::Const],
            ),
            (
                "Main.Configuration",
                HeaderValue::Record {
                    name: "Settings".to_owned(),
                    fields: vec![nineto5_ast::HeaderRecordField {
                        name: Some("answer".to_owned()),
                        value: HeaderValue::U14(42),
                    }],
                },
                vec![LabelModifier::Const],
            ),
        ] {
            compiler.register_label(name, value, &modifiers).unwrap();
        }
        let package = compiler.compile().unwrap();
        assert_eq!(package.label_index("Main.Input"), Some(2));
        assert_eq!(package.label_index("Main.Output"), Some(0));
        assert!(package.label_index("Main.Message").is_none());
        assert!(package.label_index("Main.Configuration").is_none());
        let output = package.get_label(0).unwrap().day;
        let letter = package.label_named("Main.Letter").unwrap().day;
        let machine = run(package);
        assert_eq!(machine.read_ram_byte(output).unwrap(), 42);
        assert_eq!(machine.read_ram_byte(letter).unwrap(), b'e');
    }

    #[test]
    fn individual_globals_export_runtime_and_const_labels() {
        let source = "name: Main\nschedules: [helpers]\n---\nMon 30 Nov 2026 Start:\n  on Output\n  book HostValue\n  shelve Text[1]\n  on Letter\n  unshelve\n  halt\nu14 Output\nchar Letter\n";
        let helpers = "name: Helpers\n---\nMon 30 Nov 2026 Start:\n  halt\n";
        let mut compiler = compiler(
            source,
            BTreeMap::from([("helpers".to_owned(), helpers.to_owned())]),
        );
        compiler
            .register_label("HostValue", HeaderValue::U14(42), &[])
            .unwrap();
        compiler
            .register_label(
                "Text",
                HeaderValue::String("hi".to_owned()),
                &[LabelModifier::Const],
            )
            .unwrap();
        let package = compiler.compile().unwrap();
        let output = package.label_named("Main.Output").unwrap().day;
        let letter = package.label_named("Main.Letter").unwrap().day;
        let index = package.label_index("Helpers.HostValue").unwrap();
        assert!(package.source_map.labels[&index].global);
        let machine = run(package);
        assert_eq!(machine.read_ram_byte(output).unwrap(), 42);
        assert_eq!(machine.read_ram_byte(letter).unwrap(), b'i');
    }

    #[test]
    fn registered_labels_work_with_incremental_schedule_sources() {
        let mut compiler = compiler("", BTreeMap::new());
        compiler
            .register_label("Future.Value", HeaderValue::U14(1234), &[])
            .unwrap();
        compiler
            .add_schedule_source(
                "name: Future\n---\nMon 30 Nov 2026 Start:\n  shelve Value\n  halt\n",
            )
            .unwrap();
        let package = compiler.try_into_package().unwrap();
        assert!(package.label_named("Future.Value").is_some());
    }

    #[test]
    fn schedule_qualified_record_registration_is_available_to_that_schedule() {
        let source = "name: Main\n---\nMon 30 Nov 2026 Start:\n  on Output\n  book PositionValue.x\n  halt\nu7 Output\n";
        let mut compiler = compiler(source, BTreeMap::new());
        compiler
            .register_record(
                "Main.Position",
                12,
                vec![("x".to_owned(), HostFieldType::Value(T::U7))],
            )
            .unwrap();
        compiler
            .register_label(
                "Main.PositionValue",
                HeaderValue::Record {
                    name: "Position".to_owned(),
                    fields: vec![HeaderRecordField {
                        name: Some("x".to_owned()),
                        value: HeaderValue::U7(7),
                    }],
                },
                &[],
            )
            .unwrap();
        let package = compiler.compile().unwrap();
        let output = package.label_named("Main.Output").unwrap().day;
        let machine = run(package);
        assert_eq!(machine.read_ram_byte(output).unwrap(), 7);
    }

    #[test]
    fn labels_use_registered_host_record_types() {
        let source = "name: Main\n---\nMon 30 Nov 2026 Start:\n  on Output\n  book Configuration.answer\n  halt\nu14 Output\n";
        let mut compiler = compiler(source, BTreeMap::new());
        compiler
            .register_record(
                "Settings",
                12,
                vec![("answer".to_owned(), HostFieldType::Value(T::U14))],
            )
            .unwrap();
        compiler
            .register_label(
                "Main.Configuration",
                HeaderValue::Record {
                    name: "Settings".to_owned(),
                    fields: vec![HeaderRecordField {
                        name: Some("answer".to_owned()),
                        value: HeaderValue::U14(42),
                    }],
                },
                &[],
            )
            .unwrap();
        let package = compiler.compile().unwrap();
        let output = package.label_named("Main.Output").unwrap().day;
        let machine = run(package);
        assert_eq!(machine.read_ram_byte(output).unwrap(), 42);
    }

    #[test]
    fn global_constants_survive_incremental_schedule_additions() {
        let mut compiler = compiler("", BTreeMap::new());
        compiler
            .register_label(
                "Message",
                HeaderValue::String("hi".to_owned()),
                &[LabelModifier::Const],
            )
            .unwrap();
        compiler
            .add_schedule_source("name: Future\n---\nMon 30 Nov 2026 Start:\n  halt\n")
            .unwrap();
        compiler.add_schedule_source("name: Consumer\n---\nMon 30 Nov 2026 Start:\n  shelve Message[1]\n  on Output\n  unshelve\n  halt\nchar Output\n").unwrap();
        let package = compiler.try_into_package().unwrap();
        let output = package.label_named("Consumer.Output").unwrap().day;
        assert!(package.label_named("Future.Message").is_none());
        let machine = run(package);
        assert_eq!(machine.read_ram_byte(output).unwrap(), b'i');
    }

    #[test]
    fn initializers_determine_scalar_widths_and_array_element_types() {
        let source = "name: Main\n---\nMon 30 Nov 2026 Start:\n  halt\n";
        let mut compiler = compiler(source, BTreeMap::new());
        for (name, value) in [
            ("Main.Narrow", HeaderValue::U7(0)),
            ("Main.Wide", HeaderValue::U14(0)),
            ("Main.Signed", HeaderValue::I14(-1)),
            (
                "Main.Numbers",
                HeaderValue::ArrayValues(vec![HeaderValue::U14(1), HeaderValue::U14(1234)]),
            ),
            (
                "Main.Floats",
                HeaderValue::Array {
                    value: Box::new(HeaderValue::F14(1.5)),
                    len: 2,
                },
            ),
        ] {
            compiler.register_label(name, value, &[]).unwrap();
        }
        let package = compiler.compile().unwrap();
        for (name, expected) in [
            ("Main.Narrow", T::U7),
            ("Main.Wide", T::U14),
            ("Main.Signed", T::I14),
        ] {
            let label = package.label_named(name).unwrap();
            assert_eq!(package.get_type(label.kind).unwrap().tag(), expected.tag());
        }
        for (name, expected) in [("Main.Numbers", T::U14), ("Main.Floats", T::F14)] {
            let label = package.label_named(name).unwrap();
            let descriptor = package.get_type(label.kind).unwrap();
            assert_eq!(descriptor.tag(), nineto5_lang::CalendarTypeTag::Array);
            assert_eq!(descriptor.value_span, 4);
            assert_eq!(
                package.types[usize::from(descriptor.payload)].tag(),
                expected.tag()
            );
        }
    }

    #[test]
    fn rejects_empty_or_mixed_type_host_arrays() {
        let mut compiler = compiler("", BTreeMap::new());
        for value in [
            HeaderValue::ArrayValues(vec![]),
            HeaderValue::ArrayValues(vec![HeaderValue::U7(1), HeaderValue::U14(2)]),
        ] {
            assert!(compiler.register_label("Main.Invalid", value, &[]).is_err());
        }
    }

    #[test]
    fn rejects_conflicts_and_uncompiled_owners() {
        let source = "name: Main\n---\nMon 30 Nov 2026 Start:\n  halt\nu14 Value\n";
        let mut c = compiler(source, BTreeMap::new());
        c.register_label("Value", HeaderValue::U14(1), &[]).unwrap();
        assert!(format!("{:#}", c.compile().unwrap_err()).contains("declared by host and source"));
        let mut c = compiler(source, BTreeMap::new());
        c.register_label("Main.Value", HeaderValue::U14(1), &[])
            .unwrap();
        assert!(c
            .register_label("Main.Value", HeaderValue::U14(2), &[])
            .is_err());
        assert!(format!("{:#}", c.compile().unwrap_err()).contains("declared by host and source"));
        let mut c = compiler(source, BTreeMap::new());
        c.register_label("Missing.Value", HeaderValue::U14(1), &[])
            .unwrap();
        assert!(format!("{:#}", c.compile().unwrap_err()).contains("never compiled"));
    }
}
