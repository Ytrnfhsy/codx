//! Killcams and the summary between matches.

use super::*;

impl GameClient {
    /// A battle royale's best moments are the server's (it saw the whole island), the
    /// main one first, each a card until its replay has come; then our own the server
    /// did not tell.
    pub(super) fn sync_br_moments(&mut self) {
        use crate::highlights::Clip;
        if self.mode != Mode::Br {
            return;
        }
        let Some(moments) = self.summary.as_ref().map(|s| s.0.moments.clone()) else {
            return;
        };
        let (me, hide) = (self.my_id, self.hide_bot_stats);
        let mut have = std::mem::take(&mut self.highlights.clips);
        let mut out: Vec<Clip> = Vec::new();
        for (i, m) in moments.iter().enumerate() {
            if hide && m.bot && m.who != me {
                continue;
            }
            let i = i as u8;
            let came = self.clips.done.get(&i);
            match have.iter().position(|c| c.moment == Some(i)) {
                Some(k) if !(have[k].card && came.is_some()) => out.push(have.remove(k)),
                _ => out.push(Clip::of_moment(i, m, came)),
            }
        }
        // ours the server told already are its
        let told = |c: &Clip| {
            moments.iter().any(|m| {
                m.who == c.who().0
                    && m.whom == c.info_victim_name()
                    && m.kind != MomentKind::ReviveUnderFire
            })
        };
        out.extend(have.into_iter().filter(|c| c.moment.is_none() && !told(c)));
        self.highlights.clips = out;
    }

    /// After a match or round ends, everybody watches the last kill again in slow motion.
    pub(super) fn queue_final_killcam(&mut self, now: f64) {
        let since = self.server_now() - 6.0;
        let Some((_, killer, victim, cause, headshot, gear)) = self.recorder.last_kill(since)
        else {
            return;
        };
        let name = |id: u8| -> String {
            self.scoreboard
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| "?".into())
        };
        let (killer_name, victim_name) = (name(killer), name(victim));
        let killer_team = self
            .scoreboard
            .iter()
            .find(|r| r.id == killer)
            .map(|r| r.team)
            .unwrap_or(Team::Spectator);
        self.killcam = None;
        self.pending_killcam = Some((
            now + FINAL_KILLCAM_DELAY,
            KillInfo {
                killer,
                victim,
                killer_name,
                victim_name,
                killer_team,
                cause,
                headshot,
                gear,
            },
            true,
        ));
    }

    pub(super) fn start_killcam(&mut self, info: KillInfo, final_cam: bool) {
        // the replay ends at the moment the victim went down
        let since = self.server_now() - 8.0;
        let Some(t_kill) = self.recorder.death_time(info.victim, since) else {
            return;
        };
        self.killcam = Killcam::new(&self.recorder, info, t_kill, final_cam);
    }

    /// The results screen is up: the match is over and its final kill has been shown.
    pub fn summary_active(&self) -> bool {
        self.state == MatchState::PostMatch
            && self.summary.is_some()
            && !self.final_killcam_waiting()
            && !self.killcam.as_ref().is_some_and(|k| k.final_cam)
    }

    /// The final killcam (end of a round or match) is about to play.
    pub fn final_killcam_waiting(&self) -> bool {
        self.pending_killcam.as_ref().is_some_and(|p| p.2)
    }

    /// Skips the killcam that is playing or about to play (the final one cannot be
    /// skipped). Returns whether there was one.
    pub fn skip_killcam(&mut self) -> bool {
        let skippable = self.killcam.as_ref().is_some_and(|k| !k.final_cam)
            || self.pending_killcam.as_ref().is_some_and(|p| !p.2);
        if skippable {
            self.killcam = None;
            self.pending_killcam = None;
        }
        skippable
    }
}
