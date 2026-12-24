//! Scoreboard objectives and sidebar state from clientbound packets.
use crate::error::Result;
use crate::io::Reader;
use crate::nbt::read_component;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ScoreEntry {
    pub score: i32,
    pub display: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Objective {
    pub name: String,
    pub display_name: String,
    pub render_type: i32,
    pub scores: HashMap<String, ScoreEntry>,
}

/// Client-side copy of the scoreboard objectives plus which one is shown in
/// each display slot. Only the sidebar (slot 1) is tracked in detail because
/// that is what the HUD renders.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scoreboard {
    pub objectives: HashMap<String, Objective>,
    pub sidebar: Option<String>,
}

fn read_number_format(r: &mut Reader<'_>) -> Result<()> {
    let kind = r.read_varint()?;
    // 0 = blank, 1 = styled(Component), 2 = fixed(Component)
    if kind == 1 || kind == 2 {
        let _ = read_component(r)?;
    }
    Ok(())
}

impl Scoreboard {
    pub fn handle_set_objective(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let name = r.read_utf(32767)?;
        let method = r.read_u8()?;
        if method == 0 || method == 2 {
            let display_name = read_component(r)?;
            let render_type = r.read_varint()?;
            if r.read_bool()? { read_number_format(r)?; }
            let entry = self.objectives.entry(name.clone()).or_insert_with(|| Objective { name: name.clone(), ..Objective::default() });
            entry.display_name = display_name;
            entry.render_type = render_type;
        } else if method == 1 {
            self.objectives.remove(&name);
            if self.sidebar.as_deref() == Some(name.as_str()) { self.sidebar = None; }
        }
        Ok(())
    }

    pub fn handle_display_objective(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let slot = r.read_varint()?;
        let name = r.read_utf(32767)?;
        if slot == 1 {
            self.sidebar = if name.is_empty() { None } else { Some(name) };
        }
        Ok(())
    }

    pub fn handle_set_score(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let owner = r.read_utf(32767)?;
        let objective = r.read_utf(32767)?;
        let score = r.read_varint()?;
        let display = if r.read_bool()? { Some(read_component(r)?) } else { None };
        if r.read_bool()? { read_number_format(r)?; }
        let entry = self.objectives.entry(objective.clone()).or_insert_with(|| Objective { name: objective, ..Objective::default() });
        entry.scores.insert(owner, ScoreEntry { score, display });
        Ok(())
    }

    pub fn handle_reset_score(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let owner = r.read_utf(32767)?;
        if r.read_bool()? {
            let objective = r.read_utf(32767)?;
            if let Some(o) = self.objectives.get_mut(&objective) { o.scores.remove(&owner); }
        } else {
            for o in self.objectives.values_mut() { o.scores.remove(&owner); }
        }
        Ok(())
    }

    /// Title and lines of the sidebar (score descending, then owner text),
    /// or None when no sidebar objective is displayed.
    pub fn sidebar_view(&self) -> Option<(String, Vec<(String, i32)>)> {
        let name = self.sidebar.as_deref()?;
        let objective = self.objectives.get(name)?;
        let mut lines: Vec<(String, i32)> = objective.scores.iter().map(|(owner, entry)| (owner.clone(), entry.score)).collect();
        lines.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Some((objective.display_name.clone(), lines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn nbt_text(w: &mut Writer, text: &str) {
        w.u8(10);
        w.u8(8); w.u16(4); w.bytes(b"text"); w.u16(text.len() as u16); w.bytes(text.as_bytes());
        w.u8(0);
    }

    #[test]
    fn objective_sidebar_and_scores() {
        let mut w = Writer::new();
        w.utf("sidebar_obj");
        w.u8(0);
        nbt_text(&mut w, "XYCL Board");
        w.varint(0);
        w.bool(false);
        let bytes = w.into_vec();
        let mut sb = Scoreboard::default();
        sb.handle_set_objective(&mut Reader::new(&bytes)).unwrap();

        let mut w = Writer::new();
        w.varint(1);
        w.utf("sidebar_obj");
        let bytes = w.into_vec();
        sb.handle_display_objective(&mut Reader::new(&bytes)).unwrap();

        for (owner, score) in [("Alice", 12), ("Bob", 30)] {
            let mut w = Writer::new();
            w.utf(owner);
            w.utf("sidebar_obj");
            w.varint(score);
            w.bool(false);
            w.bool(false);
            let bytes = w.into_vec();
            sb.handle_set_score(&mut Reader::new(&bytes)).unwrap();
        }
        let (title, lines) = sb.sidebar_view().unwrap();
        assert_eq!(title, "XYCL Board");
        assert_eq!(lines, vec![("Bob".into(), 30), ("Alice".into(), 12)]);

        // Remove one score, then the whole objective.
        let mut w = Writer::new();
        w.utf("Bob");
        w.bool(true);
        w.utf("sidebar_obj");
        let bytes = w.into_vec();
        sb.handle_reset_score(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(sb.sidebar_view().unwrap().1, vec![("Alice".into(), 12)]);

        let mut w = Writer::new();
        w.utf("sidebar_obj");
        w.u8(1);
        let bytes = w.into_vec();
        sb.handle_set_objective(&mut Reader::new(&bytes)).unwrap();
        assert!(sb.sidebar_view().is_none());
    }
}