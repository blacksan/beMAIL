//! Stands in for `ui/event.rs` until that is merged.
#![allow(dead_code)]

use bemail_engine::{CalendarDate, EventId, Timestamp};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, EventEmitter, Window, div, px};

use crate::service::Service;
use crate::theme::Theme;
use crate::ui::widgets::card;

#[derive(Clone, Debug, PartialEq)]
pub enum EventStart {
    Show {
        event: EventId,
        occurrence: i64,
    },
    New {
        day: CalendarDate,
        zone_now: Timestamp,
    },
}

pub enum EventPaneEvent {
    Closed,
    Changed,
}

pub struct EventPane {
    theme: Theme,
    pub start: EventStart,
    pub unsaved: bool,
}

impl EventEmitter<EventPaneEvent> for EventPane {}

impl EventPane {
    pub fn new(
        _: Service,
        theme: Theme,
        start: EventStart,
        _: String,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self {
            theme,
            start,
            unsaved: false,
        }
    }

    pub fn has_unsaved(&self, _: &App) -> bool {
        self.unsaved
    }
}

impl Render for EventPane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        card(&self.theme)
            .size_full()
            .p(px(20.))
            .child(div().child(format!("{:?}", self.start)))
    }
}
