use gpui::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    pub id: usize,
    pub name: SharedString,
    pub unread: usize,
    pub icon: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Email {
    pub id: usize,
    pub folder_id: usize,
    pub sender: SharedString,
    pub address: SharedString,
    pub subject: SharedString,
    pub preview: SharedString,
    pub date: SharedString,
    pub unread: bool,
    pub starred: bool,
}

pub struct Workspace {
    pub folders: Vec<Folder>,
    pub emails: Vec<Email>,
    pub selected_folder_id: usize,
    pub selected_email_id: Option<usize>,
}

impl Workspace {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        let folders = vec![
            Folder { id: 1, name: "Inbox".into(), unread: 12, icon: "📥".into() },
            Folder { id: 2, name: "Starred".into(), unread: 3, icon: "⭐".into() },
            Folder { id: 3, name: "Sent".into(), unread: 0, icon: "📤".into() },
            Folder { id: 4, name: "Drafts".into(), unread: 1, icon: "📝".into() },
            Folder { id: 5, name: "Archive".into(), unread: 0, icon: "📦".into() },
            Folder { id: 6, name: "Spam".into(), unread: 24, icon: "🚫".into() },
            Folder { id: 7, name: "Trash".into(), unread: 0, icon: "🗑".into() },
        ];

        let emails = vec![
            Email {
                id: 1, folder_id: 1, sender: "Alice Chen".into(), address: "alice@company.com".into(),
                subject: "Re: Q1 Planning Session".into(),
                preview: "Hey team, I've updated the roadmap document with the changes we discussed yesterday...".into(),
                date: "10:24 AM".into(), unread: true, starred: true,
            },
            Email {
                id: 2, folder_id: 1, sender: "GitHub".into(), address: "notifications@github.com".into(),
                subject: "[zem] PR #42: Add IMAP idle support".into(),
                preview: "lukek opened a pull request in zem-app/zem: This PR adds IMAP IDLE support for...".into(),
                date: "9:51 AM".into(), unread: true, starred: false,
            },
            Email {
                id: 3, folder_id: 1, sender: "Bob Martinez".into(), address: "bobm@design.co".into(),
                subject: "Design review: New sidebar mockups".into(),
                preview: "Hi! I've attached the latest mockups for the sidebar redesign. The key changes...".into(),
                date: "Yesterday".into(), unread: false, starred: false,
            },
        ];

        Self {
            folders,
            emails,
            selected_folder_id: 1,
            selected_email_id: None,
        }
    }

    pub fn select_folder(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.selected_folder_id != id {
            self.selected_folder_id = id;
            self.selected_email_id = None; // Reset selected email when switching folder
            cx.notify();
        }
    }

    pub fn select_email(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.selected_email_id != Some(id) {
            self.selected_email_id = Some(id);
            // Mark as read if it was unread
            if let Some(email) = self.emails.iter_mut().find(|e| e.id == id) {
                if email.unread {
                    email.unread = false;
                }
            }
            cx.notify();
        }
    }
    
    pub fn filtered_emails(&self) -> Vec<Email> {
        self.emails.iter().filter(|e| e.folder_id == self.selected_folder_id).cloned().collect()
    }
}
