use super::Tab;
use crate::{input::Point, jobs::Cancel};
use anyhow::{Result, ensure};
use serde_json::json;

impl Tab {
    pub fn editable_at(&mut self, p: Point, token: &Cancel) -> Result<bool> {
        self.editable(Some(p), token)
    }

    fn editable(&mut self, p: Option<Point>, token: &Cancel) -> Result<bool> {
        let script = include_str!("select-field.js").trim().trim_end_matches(';');
        let query = format!("({script})({})", json!(p));
        Ok(self.page.eval(&query, Some(token))? == true)
    }

    pub(super) fn mouse(
        &mut self,
        kind: &str,
        p: Point,
        button: &str,
        buttons: u8,
        token: Option<&Cancel>,
    ) -> Result<()> {
        self.page.send(
            "Input.dispatchMouseEvent",
            json!({"type":kind,"x":p.x,"y":p.y,
            "button":button,"buttons":buttons,"clickCount":1}),
            token,
        )?;
        Ok(())
    }
    pub(super) fn click(
        &mut self,
        p: Point,
        ms: u64,
        text: Option<&str>,
        token: &Cancel,
    ) -> Result<()> {
        ensure!(ms <= 60000, "Hold exceeds 60 seconds");
        ensure!(
            text.is_none_or(|text| text.len() <= 4096),
            "Text is too long"
        );
        let down = self.mouse("mousePressed", p, "left", 1, Some(token));
        let wait = down.and_then(|_| {
            if ms == 0 {
                token.check()
            } else {
                token.wait(ms)
            }
        });
        self.mouse("mouseReleased", p, "left", 0, None)?;
        wait?;
        if let Some(text) = text {
            ensure!(
                self.editable(None, token)?,
                "The selected control does not accept text"
            );
            token.check()?;
            self.page
                .send("Input.insertText", json!({"text":text}), Some(token))?;
        }
        Ok(())
    }
}
