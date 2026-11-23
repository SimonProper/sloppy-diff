//! owner: D1-WP3 — 10 §6.3 R20–R42; 02 C-R10–R12: load_page, repo_version, select, lane_of, guide_for, url
//! While fixtures are on the API fns come from `fake/page.rs` (04 §4, gaps/INT-fixtures.md).

use sloppy_core::{Live, Result};

use crate::AppState;
use crate::nav::{DiffRequest, Location, PageLoadEvent, Route};

#[path = "fake/page.rs"]
mod fake;

sloppy_core::io_fns! { real, fake;
    pub fn load_page(req: DiffRequest) -> Live<PageLoadEvent>;
    pub async fn repo_version(root: &str) -> Result<String>;
}

/// The params a new comparison clears (D1-R12).
pub const COMPARE_KEYS: [&str; 7] = ["from", "to", "branch", "commits", "commit", "on", "pr"];

/// D1-R12: start from `navigating_to` (else the location); `reset` deletes COMPARE_KEYS; then `next` in
/// order (non-empty → set, None or "" → delete).
pub fn url(s: &AppState, next: &[(&str, Option<&str>)], reset: bool) -> Location {
    let mut to = s.shell.navigating_to().unwrap_or(s.shell.location()).clone();
    // the old `?{params}` resolved against the page's own path, "/"
    to.route = Route::Diff;
    if reset {
        COMPARE_KEYS.iter().for_each(|k| to.delete(k));
    }
    for (k, v) in next {
        match v {
            Some(v) if !v.is_empty() => to.set(k, v),
            _ => to.delete(k),
        }
    }
    to
}

mod real {
    use std::future::Future;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::sync::Arc;

    use futures::future::{self, BoxFuture, Either, FutureExt, Shared};
    use futures::{StreamExt, join, try_join};
    use sloppy_core::cache::{Revalidated, cached_diff, pr_key, remember, revalidate_pr, store_diff};
    use sloppy_core::types::{
        BranchSelection, ChangeMode, ChangeSummary, DiffFile, DiffMode, DiffPayload, Guide, Inputs, Lane, PageData,
        ResolvedRange, Scope, Selection, branch_scope, check_scope, line_stats, next_files_version,
    };
    use sloppy_core::{Error, Live, Result, Timing, log};
    use sloppy_git as git;

    use crate::nav::{DiffRequest, Location, PageLoadEvent, Route};

    /// (current branch, default base)
    type Head = (Option<String>, Option<String>);
    type SharedHead = Shared<BoxFuture<'static, Head>>;
    /// What the diff LRU keeps: the annotated, highlighted files with their `files_version`, so a hit is the same
    /// vector under the same version.
    type Diffed = (Arc<Vec<DiffFile>>, ChangeSummary, u64);

    /// Memo key only: a std `DefaultHasher` u64 of `ref_state(root)`, as hex (I7).
    pub async fn repo_version(root: &str) -> Result<String> {
        let mut h = DefaultHasher::new();
        git::ref_state(root).await?.hash(&mut h);
        Ok(format!("{:x}", h.finish()))
    }

    /// One load's repo, memo version and step timings.
    #[derive(Clone)]
    struct Load {
        root: String,
        version: String,
        timing: Arc<Timing>,
        change_mode: ChangeMode,
    }

    impl Load {
        /// D1-R27: `measure(name, remember("{root}\0{name}\0{detail}", version, compute))`; `compute` gets `root`.
        fn cached<T, F>(
            &self,
            name: &'static str,
            detail: &str,
            compute: impl FnOnce(String) -> F + Send + 'static,
        ) -> impl Future<Output = Result<T>> + Send + 'static
        where
            T: Clone + Send + Sync + 'static,
            F: Future<Output = Result<T>> + Send + 'static,
        {
            let root = self.root.clone();
            let value = remember(format!("{root}\0{name}\0{detail}"), self.version.clone(), move || {
                compute(root).boxed()
            });
            let timing = self.timing.clone();
            async move { timing.measure(name, value).await }
        }
    }

    /// C-R10: at most one `Redirect`, else `Page`, `Diff`, then at most one `Fresh`.
    pub fn load_page(req: DiffRequest) -> Live<PageLoadEvent> {
        async_stream::stream! {
            let DiffRequest { repo, inputs, mode, change_mode, force } = req;
            let timing = Arc::new(Timing::new());
            // D1-R24
            let guides = timing.measure("guides", sloppy_ai::list_guides()).await;

            // D1-R25
            let opened = async {
                let r = repo.clone();
                let root = remember(format!("root\0{repo}"), String::new(), move || {
                    async move { git::repo_root(&r).await }.boxed()
                });
                let root = timing.measure("root", root).await?;
                let version = timing.measure("version", repo_version(&root)).await?;
                Ok::<_, Error>((root, version))
            }
            .await;
            let (root, version) = match opened {
                Ok(v) => v,
                Err(e) => {
                    log("page", &timing.header());
                    yield Ok(PageLoadEvent::Page(PageData {
                        repo, mode, inputs, change_mode, guides,
                        main: None, branch: None, default_base: None, branches: vec![], commits: vec![],
                    }));
                    yield Ok(PageLoadEvent::Diff(DiffPayload::no_diff(Some(e.to_string()))));
                    return;
                }
            };
            // D1-R26
            let main = git::main_checkout(&root).await.unwrap_or_else(|_| root.clone());
            let ld = Load { root: root.clone(), version, timing: timing.clone(), change_mode };

            // D1-R28: both reads can't fail
            let head: SharedHead = ld
                .cached("head", "", |root| async move {
                    Ok(join!(git::current_branch(&root), git::default_branch(&root)))
                })
                .map(Result::unwrap_or_default)
                .boxed()
                .shared();

            // D1-R29
            if mode == DiffMode::Branch {
                let (_, default_base) = head.clone().await;
                let name = inputs.branch.clone();
                if git::is_default_branch(&name, default_base.as_deref()) {
                    let n = name.clone();
                    // a failed branch_base is "unknown" (None), only Some(None) is "no base"
                    let base = ld
                        .cached("base", &name, move |root| async move {
                            Ok(git::branch_base(&root, &n, default_base.as_deref()).await.ok())
                        })
                        .await;
                    if let Ok(Some(None)) = base {
                        yield git::resolve_commit(&root, &name)
                            .await
                            .map(|commit| PageLoadEvent::Redirect(redirect_to(&repo, &inputs, &commit)));
                        return;
                    }
                }
            }

            // D1-R30
            let in_commit = mode == DiffMode::Commit;
            let rev = match mode {
                DiffMode::Commit => String::new(),
                DiffMode::Branch => inputs.branch.clone(),
                _ => inputs.to.clone(),
            };
            let branches = ld.cached("branches", "", |root| async move {
                Ok(git::list_branches(&root).await.unwrap_or_default())
            });
            let commits = ld.cached("commits", &format!("{in_commit}\0{rev}"), move |root| async move {
                if in_commit {
                    git::recent_commits(&root, 300).await
                } else {
                    git::list_commits(&root, &rev, 200).await
                }
            });
            let meta = async { try_join!(branches, commits).unwrap_or_default() };

            // D1-R37
            let numbered = mode == DiffMode::Pr && !inputs.pr.is_empty();
            let pr = numbered.then(|| {
                let (root, inputs, head) = (root.clone(), inputs.clone(), head.clone());
                async move {
                    let (current, default_base) = head.await;
                    // `Number(pr)`; a key for one that doesn't parse is never stored, `select` fails on it
                    let key = pr_key(&root, inputs.pr.parse().unwrap_or(0));
                    revalidate_pr(key, move || select(root, mode, inputs, current, default_base).boxed(), force)
                }
                .boxed()
                .shared()
            });
            if force && numbered {
                let _ = sloppy_gh::recent_pull_requests(&main, true);
            }
            // D1-R38
            let listed = (mode == DiffMode::Pr && inputs.pr.is_empty()).then(|| {
                sloppy_gh::recent_pull_requests(&main, force)
            });

            // D1-R33
            let selection = {
                let (ld, pr, head, inputs) = (ld.clone(), pr.clone(), head.clone(), inputs.clone());
                async move {
                    if let Some(pr) = pr {
                        return ld.timing.measure("pr", pr.await.now).await;
                    }
                    let (current, default_base) = head.await;
                    if mode == DiffMode::Worktree {
                        return select(ld.root.clone(), mode, inputs, current, default_base).await;
                    }
                    let or_null = |s: &Option<String>| s.clone().unwrap_or_else(|| "null".into());
                    let detail = format!(
                        "{}\0{}\0{}",
                        serde_json::to_string(&inputs).unwrap_or_default(),
                        or_null(&current),
                        or_null(&default_base)
                    );
                    ld.cached("select", &detail, move |root| select(root, mode, inputs, current, default_base))
                        .await
                }
            };

            // D1-R39: the diff runs while the lists and head are awaited, Page doesn't wait for it
            let diff = {
                let (ld, head, listed) = (ld.clone(), head.clone(), listed.clone());
                async move {
                    let loaded = match listed {
                        Some(listed) => ld
                            .timing
                            .measure("prs", listed.now)
                            .await
                            .map(|prs| DiffPayload { prs, ..DiffPayload::no_diff(None) }),
                        None => read(&ld, head, selection).await,
                    };
                    let mut payload = loaded.unwrap_or_else(|e| DiffPayload::no_diff(Some(e.to_string())));
                    payload.timing = ld.timing.header();
                    payload
                }
            };
            let page = async {
                let ((branches, commits), (branch, default_base)) = join!(meta, head.clone());
                PageData {
                    repo: root.clone(), mode, inputs: inputs.clone(), change_mode, guides,
                    main: Some(main.clone()), branch, default_base, branches, commits,
                }
            };
            let mut diff = std::pin::pin!(future::maybe_done(diff));
            let page = match future::select(diff.as_mut(), std::pin::pin!(page)).await {
                Either::Left((_, page)) => page.await,
                Either::Right((page, _)) => page,
            };
            log("page", &timing.header());
            yield Ok(PageLoadEvent::Page(page));
            diff.as_mut().await;
            yield Ok(PageLoadEvent::Diff(diff.as_mut().take_output().expect("the diff is done")));

            // D1-R40
            let fresh = match (listed, pr) {
                (Some(listed), _) => match changed(listed).await {
                    Some(Some(prs)) => Some(DiffPayload { prs: Some(prs), ..DiffPayload::no_diff(None) }),
                    _ => None,
                },
                (None, Some(pr)) => match changed(pr.await).await {
                    Some(next) => read(&ld, head, async { Ok(next) }).await.ok(),
                    None => None,
                },
                _ => None,
            };
            if let Some(fresh) = fresh {
                yield Ok(PageLoadEvent::Fresh(fresh));
            }
        }
        .boxed()
    }

    /// GAP(D1-WP3-2): the request carries no `Location`, so the redirect holds `repo`, the inputs that stay and
    /// `commit`/`on`; D1-WP4 lays it over the current location to keep `view`, `changes` and `ask`.
    fn redirect_to(repo: &str, inputs: &Inputs, commit: &str) -> Location {
        let mut to = Location::new(Route::Diff);
        let params = [
            ("repo", repo),
            ("from", &inputs.from),
            ("to", &inputs.to),
            ("commit", commit),
            ("on", &inputs.branch),
        ];
        for (k, v) in params.into_iter().filter(|(_, v)| !v.is_empty()) {
            to.set(k, v);
        }
        to
    }

    /// The new read when it differs from what was served; None when it failed, or `now` did, or they're equal.
    async fn changed<T: Clone + PartialEq>(r: Revalidated<T>) -> Option<T> {
        let next = r.fresh?.await.ok()?;
        let now = r.now.await.ok()?;
        (next != now).then_some(next)
    }

    /// `head.then(described(work(selection)))`
    async fn read(
        ld: &Load,
        head: SharedHead,
        selection: impl Future<Output = Result<Selection>>,
    ) -> Result<DiffPayload> {
        let (_, default_base) = head.await;
        let (selection, lane, diffed) = work(ld, selection.await?, default_base).await?;
        described(ld, selection, lane, diffed).await
    }

    /// D1-R32
    async fn select(
        root: String,
        mode: DiffMode,
        inputs: Inputs,
        current: Option<String>,
        default_base: Option<String>,
    ) -> Result<Selection> {
        let root = root.as_str();
        let plain = |from: String, to: String, range| Selection {
            from,
            to,
            range,
            branch: None,
            commit: None,
            on: None,
            pr: None,
        };
        let short = |sha: &str| sha.get(..12).unwrap_or(sha).to_string();
        match mode {
            DiffMode::Worktree => {
                let from = if !inputs.from.is_empty() {
                    inputs.from
                } else if git::resolve_commit(root, "HEAD").await.is_ok() {
                    "HEAD".into()
                } else {
                    git::empty_tree(root).await?
                };
                Ok(plain(from, String::new(), None))
            }
            DiffMode::Commit => {
                let commit = git::commit_info(root, &inputs.commit).await?;
                let to = short(&commit.hash);
                let prefer: Vec<&str> = current.as_deref().into_iter().collect();
                let (from, on) = join!(
                    async {
                        match commit.parent_hashes.first() {
                            Some(parent) => Ok(short(parent)),
                            None => git::empty_tree(root).await,
                        }
                    },
                    async {
                        if inputs.on.is_empty() {
                            git::nearest_branch(root, &commit.hash, default_base.as_deref(), &prefer)
                                .await
                                .ok()
                                .flatten()
                        } else {
                            Some(inputs.on.clone())
                        }
                    }
                );
                let range = ResolvedRange { from: from?, to };
                Ok(Selection {
                    on,
                    commit: Some(commit),
                    ..plain(range.from.clone(), range.to.clone(), Some(range))
                })
            }
            DiffMode::Pr => {
                let number = sloppy_gh::check_pr_number(&inputs.pr)?;
                let read = sloppy_gh::read_pull_request(root, number).await?;
                let range = ResolvedRange {
                    from: read.from,
                    to: read.to,
                };
                Ok(Selection {
                    pr: Some(read.pr),
                    ..plain(range.from.clone(), range.to.clone(), Some(range))
                })
            }
            DiffMode::Range => {
                let from = if inputs.from.is_empty() {
                    "HEAD".into()
                } else {
                    inputs.from
                };
                let (from_sha, to_sha) =
                    try_join!(git::resolve_start(root, &from), git::resolve_commit(root, &inputs.to))?;
                Ok(plain(
                    from,
                    inputs.to,
                    Some(ResolvedRange {
                        from: from_sha,
                        to: to_sha,
                    }),
                ))
            }
            DiffMode::Branch => {
                let about = git::describe_branch(root, &inputs.branch, default_base.as_deref()).await?;
                // JS `split('..')`: `a..b`, or one sha for both ends
                let mut ends = inputs.commits.split("..");
                let a = ends.next().unwrap_or("");
                let b = ends.next().filter(|b| !b.is_empty()).unwrap_or(a);
                let index = |sha: &str| {
                    (!sha.is_empty())
                        .then(|| {
                            about
                                .commits
                                .iter()
                                .position(|c| c.sha.starts_with(sha) || sha.starts_with(&c.sha))
                        })
                        .flatten()
                };
                if let (Some(i), Some(j)) = (index(a), index(b)) {
                    let first = about.commits[i.min(j)].sha.clone();
                    let last = about.commits[i.max(j)].sha.clone();
                    let parent = format!("{first}^");
                    let (from, to) = try_join!(git::resolve_commit(root, &parent), git::resolve_commit(root, &last))?;
                    return Ok(Selection {
                        branch: Some(BranchSelection {
                            info: about,
                            first: Some(first),
                            last: Some(last),
                        }),
                        ..plain(from.clone(), to.clone(), Some(ResolvedRange { from, to }))
                    });
                }
                let range = ResolvedRange {
                    from: about.merge_base.clone(),
                    to: about.tip.clone(),
                };
                Ok(Selection {
                    branch: Some(BranchSelection {
                        info: about,
                        first: None,
                        last: None,
                    }),
                    ..plain(range.from.clone(), range.to.clone(), Some(range))
                })
            }
        }
    }

    /// D1-R34
    async fn lane_of(root: &str, name: &str, default_base: Option<&str>) -> Result<Lane> {
        let Some(base) = git::branch_base(root, name, default_base).await? else {
            let mut commits = git::list_commits(root, name, 100).await?;
            commits.reverse();
            return Ok(Lane {
                name: name.into(),
                base: None,
                commits,
                earlier: vec![],
            });
        };
        let (commits, earlier) = try_join!(
            git::commits_in_range(root, &base.merge_base, name),
            git::list_commits(root, &base.merge_base, 50)
        )?;
        Ok(Lane {
            name: name.into(),
            base: Some(base.name),
            commits,
            earlier,
        })
    }

    /// D1-R35
    async fn work(
        ld: &Load,
        selection: Selection,
        default_base: Option<String>,
    ) -> Result<(Selection, Option<Lane>, Diffed)> {
        let lane = match selection.on.clone() {
            Some(on) => {
                let name = on.clone();
                ld.cached("lane", &on, move |root| async move {
                    Ok(lane_of(&root, &name, default_base.as_deref()).await.ok())
                })
                .await
                .ok()
                .flatten()
            }
            None => None,
        };
        let mode = ld.change_mode;
        let mode_name = match mode {
            ChangeMode::Lines => "lines",
            ChangeMode::Tokens => "tokens",
        };
        let key = (selection.range.as_ref()).map(|r| format!("{}\0{}\0{}\0{mode_name}", ld.root, r.from, r.to));
        if let Some(hit) = key.as_deref().and_then(cached_diff::<Diffed>) {
            return Ok((selection, lane, hit));
        }
        // the resolved shas whenever there are some: a ref that moved is never cached under its old commits
        let (from, to) = match &selection.range {
            Some(r) => (r.from.clone(), r.to.clone()),
            None => (selection.from.clone(), selection.to.clone()),
        };
        let t = &ld.timing;
        let mut files = sloppy_diff::parse_diff(&t.measure("diff", git::read_diff(&ld.root, &from, &to)).await?);
        // spans first, they become overlays
        let changes = t
            .measure(&format!("changes-{mode_name}"), async {
                sloppy_diff::annotate_changes(&mut files, mode)
            })
            .await;
        t.measure(
            "highlight",
            sloppy_diff::highlight_files(&ld.root, &from, &to, &mut files),
        )
        .await;
        let weight: u32 = files.iter().map(|f| line_stats(&f.hunks).lines).sum();
        let diffed: Diffed = (Arc::new(files), changes, next_files_version());
        if let Some(key) = key {
            store_diff(key, diffed.clone(), weight as usize);
        }
        Ok((selection, lane, diffed))
    }

    /// D1-R36
    async fn described(
        ld: &Load,
        selection: Selection,
        lane: Option<Lane>,
        (files, changes, files_version): Diffed,
    ) -> Result<DiffPayload> {
        let range = selection.range.as_ref().map(|r| format!("{}..{}", r.from, r.to));
        let whole_branch = selection
            .branch
            .as_ref()
            .filter(|b| b.first.is_none())
            .map(|b| b.info.name.clone());
        let scope = match (&selection.pr, &whole_branch, &range) {
            (Some(pr), _, _) => check_scope(&format!("pr-{}", pr.number))?,
            (None, Some(name), _) => branch_scope(name),
            (None, None, Some(range)) => check_scope(range)?,
            (None, None, None) => Scope::worktree(),
        };
        if let Some(range) = range.filter(|r| r != scope.as_str()) {
            sloppy_chat::adopt_threads(&ld.root, &check_scope(&range)?, &scope).await;
        }
        let threads = async { sloppy_chat::prepare_threads(sloppy_chat::load_threads(&ld.root, &scope).await, &files) };
        let (guide, threads) = join!(
            ld.timing.measure(
                "guide",
                guide_for(
                    &ld.root,
                    selection.range.as_ref(),
                    &files,
                    whole_branch.as_deref(),
                    selection.pr.as_ref().map(|p| p.number)
                ),
            ),
            ld.timing.measure("threads", threads)
        );
        let guide = guide?;
        Ok(DiffPayload {
            selection: Some(selection),
            lane,
            files,
            files_version,
            changes: Some(changes),
            guide,
            scope: Some(scope),
            threads,
            ..DiffPayload::no_diff(None)
        })
    }

    /// D1-R36 step 6: the saved guide for exactly this range, else the one written for this pull request before
    /// it was pushed to, else for a whole branch the one ending where it pointed before.
    async fn guide_for(
        root: &str,
        range: Option<&ResolvedRange>,
        files: &[DiffFile],
        branch: Option<&str>,
        pr: Option<u64>,
    ) -> Result<Option<Guide>> {
        let Some(range) = range else { return Ok(None) };
        let found = async {
            if let Some(g) = sloppy_ai::load_guide(root, &range.from, &range.to).await {
                return Ok(Some(sloppy_ai::prepare_guide(g, files)));
            }
            let mut earlier = match pr {
                Some(n) => sloppy_ai::guide_of_pr(root, n).await,
                None => None,
            };
            if let (None, Some(branch)) = (&earlier, branch) {
                let tips = git::former_tips(root, branch).await?;
                earlier = sloppy_ai::guide_ending_at(root, &tips).await;
            }
            Ok(earlier.map(|g| Guide {
                earlier: true,
                ..sloppy_ai::prepare_guide(g, files)
            }))
        };
        found.await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(href: &str) -> AppState {
        let mut s = AppState::default();
        s.shell.location = Location::parse_href(href).unwrap();
        s
    }

    // 10 §9.6 `url()` (NEW; checked against +page.svelte `url()` and COMPARE_KEYS)
    #[test]
    fn url_keeps_other_params_in_order() {
        let s = at("/?repo=%2Fr&branch=b&commits=a..c&view=guide&changes=lines");
        let to = url(&s, &[("commits", None)], false);
        assert_eq!(to.to_href(), "/?repo=%2Fr&branch=b&view=guide&changes=lines");
    }

    #[test]
    fn url_reset_drops_the_compare_keys_only() {
        let s = at("/?repo=r&from=a&to=b&branch=c&commits=d&commit=e&on=f&pr=1&changes=lines&view=guide&ask=t1");
        let to = url(&s, &[], true);
        assert_eq!(to.to_href(), "/?repo=r&changes=lines&view=guide&ask=t1");
        // set in place, append when new, "" deletes
        let to = url(
            &s,
            &[("view", Some("files")), ("commit", Some("x")), ("ask", Some(""))],
            true,
        );
        assert_eq!(to.to_href(), "/?repo=r&changes=lines&view=files&commit=x");
    }

    #[test]
    fn url_starts_from_a_navigation_in_flight() {
        let mut s = at("/?repo=r&commit=a");
        s.shell.navigating_to = Some(Location::parse_href("/?repo=r&commit=b").unwrap());
        let to = url(&s, &[("on", Some("main"))], false);
        assert_eq!(to.to_href(), "/?repo=r&commit=b&on=main");
    }
}
