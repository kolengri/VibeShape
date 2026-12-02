use crate::{Editor, button};
use rune::{El, TextEdit, row};
use vibeshape_document::units::{AngleUnit, DisplayUnits, LengthUnit};

impl Editor {
    pub(super) fn units(&self) -> DisplayUnits {
        if self.general.active {
            self.general.units
        } else {
            self.document.display_units()
        }
    }

    fn set_units(&mut self, units: DisplayUnits) -> Result<(), String> {
        if units == self.units() {
            return Ok(());
        }
        if self.general.active {
            self.change_display_units(units)
        } else {
            if self.has_draft() {
                return Err("Apply your dimension edits before changing units.".into());
            }
            let mut next = self.document.clone();
            next.set_display_units(units).map_err(|e| e.to_string())?;
            self.replace(next)?;
            self.autosave_template_project();
            Ok(())
        }
    }

    pub(super) fn update_unit_fields(&mut self, units: DisplayUnits) {
        let old = self.general.units;
        self.general.units = units;
        if old != units {
            self.general.sizes =
                [60., 40., 20., 10.].map(|n| TextEdit::new(format!("{}", units.length(n, 1))));
            self.general.drawing.distance = TextEdit::new(format!("{}", units.length(20., 1)));
            self.general.ops = Default::default();
        }
    }
}

pub(super) fn controls(s: &Editor) -> El {
    fields(s).child(
        button("close-display-units", "Done", true).on_press(|s: &mut Editor| s.show_units = false),
    )
}

pub(super) fn fields(s: &Editor) -> El {
    let ready = !s.file_busy && !s.general.busy() && (s.general.active || !s.has_draft());
    let units = s.units();
    let mut bar = row().gap(4.).padding(4.);
    for unit in LengthUnit::ALL {
        bar = bar.child(
            button(unit.label(), unit.label(), ready && units.length != unit).on_press(
                move |s: &mut Editor| {
                    s.action(|s| {
                        s.set_units(DisplayUnits {
                            length: unit,
                            ..s.units()
                        })
                    })
                },
            ),
        );
    }
    for unit in [AngleUnit::Deg, AngleUnit::Rad] {
        bar = bar.child(
            button(unit.label(), unit.label(), ready && units.angle != unit).on_press(
                move |s: &mut Editor| {
                    s.action(|s| {
                        s.set_units(DisplayUnits {
                            angle: unit,
                            ..s.units()
                        })
                    })
                },
            ),
        );
    }
    bar
}
