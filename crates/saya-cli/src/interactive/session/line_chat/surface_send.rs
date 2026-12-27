// The line loop's own turn, driven through the terminal front (`line.rs`): the
// message a run receives, the stop that ends a turn rather than the run, and the
// boundary that follows it. The full-screen surface drives [`Line::turn`]
// instead, and reads its own queue.

/// A composed message: the words the turn is recorded with, the text the turn
/// is sent as, and a line for each attachment that did not make it.
pub(crate) struct Outgoing {
    pub(crate) said: String,
    pub(crate) sent: String,
    pub(crate) left_out: Vec<String>,
    /// The documents the turn carries, for a surface that states them.
    pub(crate) documents: Vec<crate::chat::document_attach::Sent>,
}

impl Line {
    /// Sends one operator line as a turn of the run, and crosses the boundary
    /// with the turn's own report: the compaction reads the output the engine
    /// stated for this turn, never an earlier one.
    pub(super) async fn send(&mut self, message: String) -> Result<Option<Sent>, String> {
        self.send_as(message, false).await
    }

    /// `/review`: the same turn, held read-only until it settles on every way out.
    pub(super) async fn send_review(&mut self, message: String) -> Result<Option<Sent>, String> {
        self.send_as(message, true).await
    }

    async fn send_as(&mut self, message: String, review: bool) -> Result<Option<Sent>, String> {
        self.unblocked().await?;
        // One listener for the read and the turn: a Ctrl-C between the two is
        // the turn's.
        let interrupt = tokio::signal::ctrl_c();
        tokio::pin!(interrupt);
        let read = {
            let read = self.read_documents(&message);
            tokio::pin!(read);
            tokio::select! {
                biased;
                _ = &mut interrupt => {
                    self.documents().stop_reading();
                    read.await
                }
                read = &mut read => read,
            }
        };
        let named = read.map_err(|_| STOPPED_READING.to_owned())?;
        let Outgoing { said: message, sent, .. } = self.composed(message, named)?;
        let Some(run) = self.run.as_ref() else {
            return Err(ENDED.to_owned());
        };
        // The cell of the run that is open now; dropped when the turn is over.
        let posture = self.review_posture(review).map_err(str::to_owned)?;
        // A surface that reads its own turn states it (`Line::settled`): this
        // path is the terminal front's, and needs the front it reads.
        let Some(front) = self.reads.as_ref().map(Arc::clone) else {
            return Err(SURFACE_DRIVES.to_owned());
        };
        // This turn's own stop token, held here as well as by the front: a bare
        // Esc at an approval prompt cancels it from the terminal owner, and the
        // turn — never the run — is what ends when it does.
        let turn = CancellationToken::new();
        front.set_turn(turn.clone());
        // A one-turn surface's question carries its own stop — the elapsed
        // budget its scope states — and that stop ends the turn: there is no
        // next line for it to leave open.
        let question = front.one_turn_stop();
        let question_stop = async move {
            match question {
                Some(token) => token.cancelled().await,
                None => std::future::pending::<()>().await,
            }
        };
        {
            let send = run.session().send(sent);
            tokio::pin!(send);
            tokio::select! {
                _ = &mut send => {}
                _ = &mut interrupt => {
                    // The turn's own stop and the single instant the
                    // settlement sample is measured from. The message does not
                    // run, and the run stays open for the next line.
                    front.stop_turn();
                    run.session().cancel().await;
                    send.await;
                }
                _ = turn.cancelled() => {
                    // The terminal owner's own stop, recorded at the one stop
                    // instant: the question the turn left pending ends with it,
                    // and the run stays open for the next line.
                    front.stop_turn();
                    run.session().cancel().await;
                    send.await;
                }
                _ = question_stop => {
                    // The question's configured budget ran out. Its stop is
                    // already latched, so the settlement keeps that class; the
                    // turn ends here rather than starting another round.
                    front.stop_turn();
                    run.session().cancel().await;
                    send.await;
                }
            }
        }
        // Given back before the boundary, which may replace the run: the review's
        // posture is this turn's, not the session's.
        drop(posture);
        let Some(outcome) = front.take_outcome() else {
            return Ok(None);
        };
        let record = front.take_record();
        let recorded = self.recorded(&outcome);
        self.note_ending(&recorded);
        let output = self.run.as_ref().and_then(Run::take_output);
        let said = self
            .boundary(&recorded, output.clone(), &message, &record)
            .await;
        self.settled += 1;
        Ok(Some(Sent {
            turn: crate::front::SettledTurn { outcome, record },
            output,
            said,
            ended: self.take_ending(),
            data_derived: self.data_derived(),
        }))
    }

    /// The operator's message as the run receives it: `@path` mentions carry the
    /// files they name, read the way the file tools read them.
    ///
    /// One implementation for both fronts, because both send through this line: the
    /// full-screen surface drives [`Line::turn`] and the line loop drives
    /// [`Line::send`], and neither composes a message of its own. A run with no
    /// workspace attaches nothing — it has no file a run is allowed to read — and a
    /// message with no mention is returned exactly as it was typed, so a request
    /// that points at nothing costs what it always did.
    ///
    /// The commands the user ran with `!` since their last message ride ahead of
    /// it, after the mentions are read: command output is data, and a path in it
    /// is never a mention.
    ///
    /// The images the message names (`chat::image_attach`) are read from the
    /// operator's own text, before the mentions and notes are added to it, so a
    /// path in a file or in command output is never an image. They are staged for
    /// the turn that runs the composed text and shown as one transcript line each.
    /// A model known not to take images refuses the message here, in one line,
    /// before anything is sent.
    ///
    /// `named` are the documents the message mentions, read by
    /// [`read_documents`](Self::read_documents). Their text is sent and never
    /// recorded, so what is sent and what was said may differ.
    fn composed(
        &mut self,
        message: String,
        named: Vec<crate::chat::document_attach::Taken>,
    ) -> Result<Outgoing, String> {
        let documents = ReadDocuments {
            named,
            attached: Vec::new(),
        };
        self.composed_with(message, Vec::new(), "", documents)
    }

    /// The documents this chat holds.
    pub(crate) fn documents(&self) -> Arc<crate::documents::shelf::Shelf> {
        Arc::clone(&self.parts.documents)
    }

    /// The folder mentions are read from, when the run has one.
    pub(crate) fn mention_folder(&self) -> Option<std::path::PathBuf> {
        match self.shape.workspace() {
            crate::chat::Workspace::None => None,
            _ => self.parts.folder.clone(),
        }
    }

    /// Reads the documents the message mentions, off this thread. A run with no
    /// workspace reads none.
    async fn read_documents(
        &self,
        message: &str,
    ) -> Result<
        Vec<crate::chat::document_attach::Taken>,
        crate::chat::document_attach::Stopped,
    > {
        let reading = self.parts.documents.reading();
        crate::chat::document_attach::take_named(message, self.mention_folder(), &reading.stop)
            .await
    }

    /// The skills the run is composed with.
    pub(crate) fn skills(&self) -> &crate::plugins::skills::Skills {
        &self.parts.skills
    }

    /// [`composed`](Self::composed) for a surface whose message also carries
    /// images as data (an editor attaches them as bytes, not as a path in the
    /// text): they ride the turn with the ones the text names, under the same
    /// count bound and the same model refusal.
    pub(crate) fn composed_with(
        &mut self,
        message: String,
        extra: Vec<saya_agent::ImageBlock>,
        context: &str,
        documents: ReadDocuments,
    ) -> Result<Outgoing, String> {
        // A `/name words` line carries that skill: its text joins after the
        // attachments are read, so nothing in a skill attaches a file.
        let skill = self.parts.skills.turn_block(&message).transpose()?;
        let folder = match self.shape.workspace() {
            crate::chat::Workspace::None => None,
            _ => self.parts.folder.as_deref(),
        };
        let mut attached = crate::chat::image_attach::attach(&message, folder);
        for image in extra {
            if attached.images.len() == crate::chat::image_attach::MAX_IMAGES {
                return Err(format!(
                    "only {} images ride one message",
                    crate::chat::image_attach::MAX_IMAGES
                ));
            }
            attached.images.push(image);
        }
        if !attached.images.is_empty() {
            let ai = &self.parts.runtime.resolved.ai;
            if let Some(refusal) =
                crate::chat::image_attach::model_refusal(&ai.model, ai.model_accepts_images())
            {
                return Err(refusal);
            }
        }
        let mut left_out: Vec<String> = (attached.lines.iter())
            .filter(|line| line.starts_with(crate::chat::image_attach::LEFT_OUT))
            .cloned()
            .collect();
        for line in attached.lines {
            self.front
                .emit(crate::chat::ChatEvent::Notice { message: line });
        }
        let ReadDocuments { named, attached: mut read } = documents;
        let (mut message, spent, refused) = self.mentioned(message, &named);
        for line in refused {
            let event = crate::chat::ChatEvent::Notice {
                message: line.clone(),
            };
            self.front.emit(event);
            left_out.push(line);
        }
        for (name, document) in &read {
            message.push('\n');
            message.push_str(&crate::chat::document_attach::line(name, document));
        }
        // Nothing refuses the message from here on, so what it carries is held.
        read.extend(
            (named.into_iter()).filter_map(|taken| Some((taken.name, taken.read.ok()?))),
        );
        let carried =
            crate::chat::document_attach::carry(read, spent, &self.parts.documents);
        for line in carried.told() {
            self.front
                .emit(crate::chat::ChatEvent::Notice { message: line });
        }
        let message = match skill {
            Some(block) => format!("{message}\n\n{block}"),
            None => message,
        };
        let message = self.notes.attach(message);
        // The pictures are held for the turn by its whole text, so what is
        // staged is exactly what is sent: nothing may be added after this.
        let mut sent = String::new();
        for ahead in [context, carried.blocks.as_str()] {
            if !ahead.is_empty() {
                sent.push_str(ahead);
                sent.push_str("\n\n");
            }
        }
        sent.push_str(&message);
        if let Some(run) = self.run.as_ref() {
            run.job().stage_images(&sent, attached.images);
        }
        Ok(Outgoing {
            said: message,
            sent,
            left_out,
            documents: carried.sent,
        })
    }

    /// The message with the files its `@path` mentions name attached, and a
    /// line for each one that was not; between them, the bytes they took.
    fn mentioned(
        &self,
        message: String,
        documents: &[crate::chat::document_attach::Taken],
    ) -> (String, usize, Vec<String>) {
        if crate::chat::mention_attach::mentioned(&message).is_empty()
            || self.shape.workspace() == crate::chat::Workspace::None
        {
            return (message, 0, Vec::new());
        }
        let Some(folder) = self.parts.folder.as_deref() else {
            return (message, 0, Vec::new());
        };
        // The run's own contained workspace, opened the one way the file tools open
        // it, so the mention's read is the read tool's read.
        match saya_harness::workspace::Workspace::open(folder) {
            Ok(workspace) => {
                let mut refused = Vec::new();
                let (carried, spent) = crate::chat::mention_attach::attach_noting(
                    &message,
                    Some(&workspace),
                    documents,
                    &mut refused,
                );
                (carried, spent, refused)
            }
            Err(error) => {
                let line = format!("mentioned files not attached ({error})");
                (message, 0, vec![line])
            }
        }
    }
}

/// What a message whose document was stopped while it was read says.
const STOPPED_READING: &str = "reading the document was stopped: the message was not sent";
