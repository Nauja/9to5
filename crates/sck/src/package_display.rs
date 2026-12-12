//! Display-oriented helpers for compiled packages.

use nineto5_core::{CalendarDay, U7_MAX, u7, u14};
use nineto5_lang::{Label, Memory, Package};

/// Convenience operations used by SCK metadata views and diagnostics.
pub trait PackageDisplay {
    fn get_byte(&self, day: i32) -> u7;
    fn get_day(&self, day: i32) -> Option<u14>;
    fn schedule(&self) -> &nineto5_lang::Schedule;
    fn schedule_named(&self, name: &str) -> Option<&nineto5_lang::Schedule>;
    fn label_index(&self, qualified_name: &str) -> Option<CalendarDay>;
    fn label_named(&self, qualified_name: &str) -> Option<Label>;
    fn label_placements(&self) -> Vec<(u32, String, i32)>;
    fn label_location(&self, name: &str) -> Option<(u32, i32)>;
}

impl PackageDisplay for Package {
    fn get_byte(&self, day: i32) -> u7 {
        if day < 0 {
            return 0;
        }
        let day = day as usize;
        if day >= usize::from(self.source_map.program_map_size) {
            return self
                .ram
                .get(day - usize::from(self.source_map.program_map_size))
                .copied()
                .unwrap_or(0);
        }
        self.rom
            .get(day)
            .map(|word| (word & u14::from(U7_MAX)) as u7)
            .unwrap_or(0)
    }

    fn get_day(&self, _day: i32) -> Option<u14> {
        None
    }

    fn schedule(&self) -> &nineto5_lang::Schedule {
        self.source_map
            .schedules
            .get(usize::try_from(self.source_map.entry).unwrap_or(usize::MAX))
            .expect("entry schedule is not loaded")
    }

    fn schedule_named(&self, name: &str) -> Option<&nineto5_lang::Schedule> {
        self.source_map
            .schedules
            .iter()
            .find(|schedule| schedule.header.name.as_deref() == Some(name))
    }

    fn label_index(&self, qualified_name: &str) -> Option<CalendarDay> {
        self.source_map
            .labels
            .iter()
            .find_map(|(index, label)| (label.name == qualified_name).then_some(*index))
    }

    fn label_named(&self, qualified_name: &str) -> Option<Label> {
        self.label_index(qualified_name)
            .and_then(|index| self.get_label(index).ok())
    }

    fn label_placements(&self) -> Vec<(u32, String, i32)> {
        self.source_map
            .labels
            .iter()
            .filter_map(|(index, label)| {
                let target = self.get_label(*index).ok()?;
                Some((
                    label.schedule,
                    label.bare_name().to_owned(),
                    i32::from(target.day),
                ))
            })
            .collect()
    }

    fn label_location(&self, name: &str) -> Option<(u32, i32)> {
        self.source_map.labels.iter().find_map(|(index, label)| {
            if label.bare_name() != name {
                return None;
            }
            let target = self.get_label(*index).ok()?;
            Some((label.schedule, i32::from(target.day)))
        })
    }
}
