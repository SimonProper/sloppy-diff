use super::*;
use crate::ui::chat::images::Bag;

impl Threads {
    /// D5-R59, with the field's `images` (a retry asks with the question's own). Returns the request id; the result
    /// arrives as `ChatMsg::Asked { req, .. }`. Once the question is saved its field's images are its own.
    pub fn ask(
        &mut self,
        b: &Bridge<AppState>,
        text: &str,
        images: Vec<String>,
        thread: Option<&str>,
        o: ChatOpts,
    ) -> u64 {
        let mut request = self.chat_request(text, thread, o);
        if !o.retry {
            request.question.images = images;
        }
        self.next_req += 1;
        let req = self.next_req;
        self.requests.insert(req, (thread.map(str::to_string), o.retry));
        let b2 = b.clone();
        let bag = Bag::Chat(thread.unwrap_or_default().to_string());
        // GAP(D5-WP3-3): the real backend is D5-WP2's
        b.command(sloppy_chat::ask_claude(request), move |s, tx, r| {
            if r.is_ok() && !o.retry {
                s.images.take(&bag);
            }
            let result = r.map_err(|e| e.to_string());
            s.threads.update(&b2, ChatMsg::Asked { req, result }, tx);
            sync(s, &b2, tx);
        });
        req
    }

    pub(super) fn chat_request(&self, text: &str, thread: Option<&str>, o: ChatOpts) -> ChatRequest {
        let added = self.attached.get(thread.unwrap_or("")).cloned().unwrap_or_default();
        let mut question = Question {
            images: Vec::new(),
            text: text.to_string(),
            span: None,
            path: None,
            thread: None,
            context: None,
            section: None,
            retry: None,
            model: None,
            effort: None,
        };
        if let Some(t) = thread {
            if let Some(tuned) = self.tuned.get(t) {
                question.model = tuned.model.clone();
                question.effort = tuned.effort;
            }
            question.thread = Some(t.to_string());
            question.retry = Some(o.retry);
            question.context = (!o.retry).then(|| added.iter().map(context_ref).collect());
        } else {
            question.model = Some(self.model.clone());
            question.effort = Some(self.effort);
            if let Some((first, rest)) = added.split_first() {
                match lines_of(&first.anchor) {
                    Some(span) => question.span = Some(span),
                    None => question.path = Some(first.anchor.path.clone()),
                }
                question.section = first.section.clone();
                question.context = Some(rest.iter().map(context_ref).collect());
            }
        }
        let c = &self.config;
        ChatRequest {
            repo: c.repo.clone(),
            from: c.from.clone(),
            to: c.to.clone(),
            pr: c.pr,
            branch: c.branch.clone(),
            question,
        }
    }

    pub(super) fn asked_success(&mut self, saved: Thread, thread: Option<&str>, retry: bool) -> String {
        let id = saved.id.clone();
        self.upsert(saved);
        self.lost.remove(&id);
        if let Some(t) = thread {
            self.replies.remove(t);
            self.tuned.remove(t);
            // A retry keeps lines added since the last question for the next one.
            if !retry {
                self.attached.remove(t);
            }
        } else {
            self.new_chat.clear();
            self.attached.remove("");
        }
        id
    }

    /// `ask("", id, {retry: true})`.
    pub fn retry(&mut self, b: &Bridge<AppState>, id: &str) -> u64 {
        self.ask(b, "", Vec::new(), Some(id), ChatOpts { retry: true })
    }

    /// D5-R60; `scope` None = `config.scope`.
    pub fn follow(&mut self, b: &Bridge<AppState>, id: &str, scope: Option<Scope>) {
        let scope = scope.unwrap_or_else(|| self.config.scope.clone());
        let repo = self.config.repo.clone();
        let thread = id.to_string();
        self.follow_with(b, id, move || {
            // GAP(D5-WP3-3): the real backend is D5-WP2's
            sloppy_chat::follow_answer(&repo, &scope, &thread).map(|s| s.boxed())
        });
    }

    pub(super) fn follow_with(
        &mut self,
        b: &Bridge<AppState>,
        id: &str,
        open: impl FnOnce() -> sloppy_core::Result<futures::stream::BoxStream<'static, Answer>> + Send + 'static,
    ) {
        self.live.insert(
            id.to_string(),
            Live {
                answer: sloppy_chat::start_answer(),
                started_at: Instant::now(),
            },
        );
        self.lost.remove(id);
        let (thread, bridge) = (id.to_string(), b.clone());
        // the stream's items carry the bridge: `every` applies through a plain fn
        let open_stream = move |_| {
            let msg = move |m| Ok((bridge.clone(), m));
            let ended = |id: String, result| ChatMsg::FollowEnded { id, result };
            match open() {
                Err(e) => {
                    let e = match e {
                        Error::NotFound(_) => FollowError::NotFound,
                        e => FollowError::Other(e.to_string()),
                    };
                    futures::stream::once(async move { msg(ended(thread, Err(e))) }).boxed()
                }
                Ok(answers) => {
                    let (id, last, end) = (thread.clone(), msg.clone(), ended(thread, Ok(())));
                    answers
                        .map(move |answer| msg(ChatMsg::Answer { id: id.clone(), answer }))
                        .chain(futures::stream::once(async move { last(end) }))
                        .boxed()
                }
            }
        };
        // replacing an older follow of the same thread stops it
        self.follows.insert(id.to_string(), b.every(open_stream, apply_follow));
    }

    /// D5-R61: D1 calls it after each page load with a scope and a selection.
    pub fn resume(&mut self, b: &Bridge<AppState>) {
        for id in self.resumable() {
            self.follow(b, &id, None);
        }
    }

    pub(super) fn resumable(&self) -> Vec<String> {
        self.list
            .iter()
            .filter(|t| t.messages.last().is_some_and(|m| m.role == Role::User))
            .filter(|t| !self.live.contains_key(&t.id) && !self.lost.contains_key(&t.id))
            .map(|t| t.id.clone())
            .collect()
    }

    /// D5-R62: fire-and-forget `stop_answer`.
    pub fn cancel(&mut self, id: &str) {
        // GAP(D5-WP3-3)
        let _ = sloppy_chat::stop_answer(&self.config.repo, self.config.scope.as_str(), id);
    }

    /// D5-R62; the result arrives as `ChatMsg::Removed`.
    pub fn remove(&mut self, b: &Bridge<AppState>, id: &str) {
        let (repo, scope, id, b2) = (
            self.config.repo.clone(),
            self.config.scope.clone(),
            id.to_string(),
            b.clone(),
        );
        let thread = id.clone();
        // GAP(D5-WP3-3)
        let fut = async move { sloppy_chat::remove_thread(&repo, scope.as_str(), &thread).await };
        b.command(fut, move |s, tx, r| {
            let result = r.map_err(|e| e.to_string());
            s.threads.update(&b2, ChatMsg::Removed { id, result }, tx);
            sync(s, &b2, tx);
        });
    }

    /// D5-R63: an answer that failed, shown the way the server saved it.
    pub(super) fn fail(&mut self, id: &str, error: String) {
        let Some(thread) = self.list.iter().find(|t| t.id == id) else {
            return;
        };
        if thread.messages.last().map(|m| m.role) != Some(Role::User) {
            return;
        }
        let mut thread = thread.clone();
        thread.messages.push(Message {
            images: Vec::new(),
            role: Role::Assistant,
            text: String::new(),
            refs: None,
            context: None,
            created_at: sloppy_core::json::now_iso(),
            display: None,
            suggestions: Vec::new(),
            steps: None,
            thinking_tokens: None,
            thinking_ms: None,
            cost: None,
            duration_ms: None,
            model: None,
            provider: None,
            error: Some(error),
        });
        self.upsert(thread);
    }

    pub(super) fn upsert(&mut self, thread: Thread) {
        match self.list.iter_mut().find(|t| t.id == thread.id) {
            Some(t) => *t = thread,
            None => self.list.push(thread),
        }
        self.list_version += 1;
    }
}
