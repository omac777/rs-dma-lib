// rs-dma-lib/src/history.rs
//
// Unlimited session-scoped undo/redo engine using the Command Pattern.
// Actions are lightweight semantic structs, not full state snapshots.

use crate::diagram::{ObjectInstantiation, Association, Message};

/// A single user action that can be applied or reversed.
#[derive(Debug, Clone)]
pub enum Action {
    CreateDuckType(ObjectInstantiation),
    DeleteDuckType {
        object: ObjectInstantiation,
        removed_associations: Vec<Association>,
        removed_messages: Vec<Message>,
    },
    CreateAssociation(Association),
    DeleteAssociation(Association),
    CreateMessage(Message),
    DeleteMessage(Message),
    MoveDuckType {
        id: String,
        old_x: f64,
        old_y: f64,
        new_x: f64,
        new_y: f64,
    },
    UpdateDuckType {
        id: String,
        old_object: ObjectInstantiation,
        new_object: ObjectInstantiation,
    },
    UpdateMessage {
        id: String,
        old_message: Message,
        new_message: Message,
    },
    /// Reorder the global message sequence. `old_order` and `new_order` hold
    /// every message id in the sequence before and after the move. Undo
    /// restores `old_order`; redo reapplies `new_order`.
    ReorderMessages {
        old_order: Vec<String>,
        new_order: Vec<String>,
    },
}

/// The undo/redo engine. Maintains two stacks for the current session.
#[derive(Debug, Default)]
pub struct History {
    undo_stack: Vec<Action>,
    redo_stack: Vec<Action>,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a new action. Clears the redo stack (since we've branched).
    pub fn push(&mut self, action: Action) {
        self.undo_stack.push(action);
        self.redo_stack.clear();
    }

    /// Pop the last action from the undo stack and move it to redo.
    pub fn undo(&mut self) -> Option<Action> {
        let action = self.undo_stack.pop()?;
        self.redo_stack.push(action.clone());
        Some(action)
    }

    /// Pop the last action from the redo stack and move it back to undo.
    pub fn redo(&mut self) -> Option<Action> {
        let action = self.redo_stack.pop()?;
        self.undo_stack.push(action.clone());
        Some(action)
    }

    /// Check if undo is available.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Check if redo is available.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Clear all history (e.g., when loading a new project).
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}
