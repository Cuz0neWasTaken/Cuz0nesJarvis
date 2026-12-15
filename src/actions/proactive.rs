//! 1:1 port of `actions/proactive.py`.

use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use serde_json::{Map, Value};

use crate::memory::memory_manager;

pub struct ProactiveEngine {
    min_silence: Duration,
    cooldown: Duration,
    last_triggered: Option<Instant>,
    rotation: usize,
}

impl Default for ProactiveEngine {
    fn default() -> Self {
        Self {
            min_silence: Duration::from_secs(900),
            cooldown: Duration::from_secs(1200),
            last_triggered: None,
            rotation: 0,
        }
    }
}

impl ProactiveEngine {
    pub fn should_trigger(&self, last_user_speech: Instant) -> bool {
        if last_user_speech.elapsed() < self.min_silence {
            return false;
        }
        match self.last_triggered {
            None => true,
            Some(t) => t.elapsed() >= self.cooldown,
        }
    }

    pub fn mark_triggered(&mut self) {
        self.last_triggered = Some(Instant::now());
        self.rotation = self.rotation.wrapping_add(1);
    }

    pub fn build_prompt(
        &self,
        memory: &Map<String, Value>,
        monitors: Option<&[String]>,
        recent_turns: Option<&[String]>,
    ) -> String {
        let mem_str = {
            let f = memory_manager::format_memory_for_prompt(memory);
            if f.trim().is_empty() {
                "(no stored user data)".to_string()
            } else {
                f
            }
        };
        let now = Local::now();
        let time_str = now.format("%A, %B %d, %Y — %I:%M %p").to_string();
        let period = match now.hour() {
            6..=11 => "morning",
            12..=17 => "afternoon",
            18..=22 => "evening",
            _ => "late night",
        };
        let focus = match self.rotation % 3 {
            0 => "Focus on the user's active projects or goals if any are stored. Ask how something is going, or offer a relevant tip.",
            1 => "Focus on the time of day and the user's wellbeing. A warm check-in, a reminder to take a break, or something timely.",
            _ => "Focus on something genuinely interesting or useful — a fact, a suggestion, or a question based on what you know about this person.",
        };

        let mon_block = monitors
            .filter(|m| !m.is_empty())
            .map(|m| {
                let first4: Vec<&str> = m.iter().take(4).map(|s| s.as_str()).collect();
                format!(
                    "\nThe user tracks these topics: {}. You may mention one if it seems relevant.",
                    first4.join(", ")
                )
            })
            .unwrap_or_default();

        let recent_block = recent_turns
            .filter(|t| !t.is_empty())
            .map(|t| {
                let last6: Vec<&str> = t.iter().rev().take(6).rev().map(|s| s.as_str()).collect();
                format!("\nRecent conversation:\n{}", last6.join("\n"))
            })
            .unwrap_or_default();

        format!(
            "[PROACTIVE_CHECK] You are initiating a proactive check-in.\n\
             Current time: {time_str} ({period})\n\
             {mem_str}{mon_block}{recent_block}\n\n\
             Task: {focus}\n\
             Rules:\n\
             1. Speak in the user's language (default English).\n\
             2. Keep it to 1-2 short natural sentences.\n\
             3. Never mention [PROACTIVE_CHECK].\n\
             4. Do NOT call any tools.\n\
             5. Stay brief and warm."
        )
    }
}
