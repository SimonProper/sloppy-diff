<script lang="ts">
	import Button, { buttonClass } from '$lib/components/Button.svelte';
	import { tick } from 'svelte';
	import { beforeNavigate, goto, preloadData } from '$app/navigation';
	import { navigating, page } from '$app/state';
	import { slow } from '$lib/slow.svelte';
	import { scrollSpy } from '$lib/scroll-spy.svelte';
	import { remember } from '$lib/prefs';
	import { typing } from '$lib/keys';
	import { sameSha } from '$lib/refs';
	import { columnsOf, findHunk } from '$lib/diff/hunks';
	import { reveal, span as hunkSpan } from '$lib/chats/rows';
	import { repoName } from '$lib/repos';
	import { Threads } from '$lib/chats/threads.svelte';
	import ChatsLayer from '$lib/components/chats/ChatsLayer.svelte';
	import FindBar from '$lib/components/FindBar.svelte';
	import ChangesToolbar from '$lib/components/ChangesToolbar.svelte';
	import CommitCard from '$lib/components/CommitCard.svelte';
	import DiffSkeleton from '$lib/components/DiffSkeleton.svelte';
	import CommitList from '$lib/components/CommitList.svelte';
	import PrOverview from '$lib/components/pr/PrOverview.svelte';
	import PrList from '$lib/components/pr/PrList.svelte';
	import PrSkeleton from '$lib/components/pr/PrSkeleton.svelte';
	import ReviewNav from '$lib/components/pr/ReviewNav.svelte';
	import FileDiff from '$lib/components/FileDiff.svelte';
	import FileList from '$lib/components/FileList.svelte';
	import GuideDialog from '$lib/components/GuideDialog.svelte';
	import GuideRunning from '$lib/components/GuideRunning.svelte';
	import { guideJob, openIfStill } from '$lib/guide/job.svelte';
	import { getRange } from '$lib/guide/guides.remote';
	import GuideView from '$lib/components/GuideView.svelte';
	import ExplainerView from '$lib/components/ExplainerView.svelte';
	import ChangeMapView from '$lib/components/ChangeMapView.svelte';
	import RefPicker from '$lib/components/RefPicker.svelte';
	import WorktreeStrip from '$lib/components/WorktreeStrip.svelte';
	import { HEADER, modes, type Tab } from '$lib/tabs';
	import { checkoutPr, followWorktrees } from '$lib/agents/agents.remote';
	import {
		LAST_SESSION_KEY,
		linkedPr,
		loudest,
		signal,
		worktreeOfPr,
		type Place
	} from '$lib/agents/places';
	import SessionView from '$lib/components/agents/SessionView.svelte';
	import ChatHeader from '$lib/components/chat/ChatHeader.svelte';
	import { readJson, writeJson } from '$lib/storage';
	import { checkedOut } from '$lib/agents/tabs.svelte';
	import { errorText } from '$lib/errors';
	import RepoList from '$lib/components/RepoList.svelte';
	import ResizeHandle, { storedSize } from '$lib/components/ResizeHandle.svelte';
	import SidebarLayout, { PANEL_DEFAULT, PANEL_KEY } from '$lib/components/SidebarLayout.svelte';
	import ChatsLens from '$lib/components/chats/ChatsLens.svelte';
	import { revealAnchor } from '$lib/chats/rows';
	import { withPicked } from '$lib/diff/span';
	import type { Anchor } from '$lib/diff/span';
	import AddedLines from '$lib/components/chats/AddedLines.svelte';
	import { peopleOn, setMentions } from '$lib/chat/mentions';
	import StatusBadge from '$lib/components/StatusBadge.svelte';
	import { displayPath } from '$lib/diff/path';
	import { lineStats } from '$lib/diff/hunks';
	import SavedGuides from '$lib/components/SavedGuides.svelte';
	import SegmentedControl from '$lib/components/SegmentedControl.svelte';
	import AgentPicker from '$lib/components/AgentPicker.svelte';
	import { getPullRequests } from '$lib/pr/pr.remote';
	import { keepFresh } from '$lib/pr/refresh';
	import { jumpToThread } from '$lib/pr/jump';
	import type { PrSummary, PrView, ReviewThread } from '$lib/pr/types';
	import { noDiff } from './no-diff';
	import type { PageData } from './$types';

	let { data } = $props();

	// the diff streams in after the page has landed, so picking something never waits on
	// the old page. A skeleton stands in for it while it loads, a quick one keeps the last
	type Diff = Awaited<PageData['diff']> & Pick<PageData, 'mode'>;
	// svelte-ignore state_referenced_locally
	let diff = $state.raw<Diff>({ ...noDiff(), mode: data.mode });
	let ready = $state(false);
	let pending = $state(true);
	// the tab is only in the url, switching it loads nothing: what was loaded is reused
	type View = 'overview' | 'guide' | 'explainer' | 'map' | 'files';
	// a pull request opens on its overview, anything else on its diff: the one with no
	// `view` in the url
	const defaultView = $derived<View>(data.mode === 'pr' ? 'overview' : 'files');
	const asked = $derived(page.url.searchParams.get('view'));
	const urlView = $derived<View>(
		asked === 'guide' ||
			asked === 'explainer' ||
			asked === 'map' ||
			asked === 'files' ||
			(asked === 'overview' && data.mode === 'pr')
			? asked
			: defaultView
	);
	// while another diff loads the tab it's on stays, the old diff is still what's shown
	// svelte-ignore state_referenced_locally
	let held = $state<View>(urlView);
	beforeNavigate(() => (held = view));
	const view = $derived(pending ? held : urlView);

	// what's here changes in another window, an editor or a terminal, and is read again on
	// coming back. A pull request, or the list of them, moves on GitHub meanwhile too
	const onGitHub = $derived(data.mode === 'pr');
	// the open pull requests beside one follow along
	$effect(() => keepFresh(onGitHub, () => prsQuery.refresh().catch(() => {})));
	let awaited: PageData['diff'] | undefined;
	let awaitedAt = '';
	$effect(() => {
		const promise = data.diff;
		const { mode, fresh } = data;
		const at = page.url.href;
		// a tab switch hands over the same diff again
		if (promise === awaited) {
			awaitedAt = at;
			return;
		}
		// the same page loaded again, after a comment was added or deleted: what's shown
		// stays until the new read is in, nothing shows itself loading
		const again = ready && at === awaitedAt;
		awaited = promise;
		awaitedAt = at;
		if (!again) pending = true;
		// the server turns its own failures into an error, this is the stream breaking off
		const settled = promise.catch((error: unknown) =>
			noDiff(error instanceof Error ? error.message : String(error))
		);
		settled.then((loaded) => {
			// a later navigation's diff wins, whichever arrives first
			if (promise !== data.diff) return;
			diff = again ? same(loaded) : { ...loaded, mode };
			ready = true;
			pending = false;
			// a pull request comes as it was read last, then as GitHub has it now
			fresh.then((next) => {
				if (next && promise === data.diff) diff = { ...same(next), timing: loaded.timing };
			});
		});
	});

	/**
	 * A diff read again over the one shown. Between the same commits only GitHub's side
	 * moved: the files stay as they are, so nothing that reads them redoes its work
	 */
	function same(next: Awaited<PageData['diff']>): Diff {
		const [was, now] = [diff.selection?.range, next.selection?.range];
		return was && now && was.from === now.from && was.to === now.to
			? { ...next, files: diff.files, mode: diff.mode }
			: { ...next, mode: diff.mode };
	}

	const totals = $derived(lineStats(diff.files.flatMap((f) => f.hunks)));
	// only lines near the screen exist: a layout switched beside the agent panel restyles
	// only those, as does Chrome reading the page for its AI features. Finding text in them is
	// our own (FindBar), the browser's can't see the rest
	const virtualize = true;
	// the file on screen, for the sidebar. The guide follows its own steps. Read from
	// a little below where a file jumped to lands (scroll-mt-43 in FileDiff, its header
	// stuck a gap below the bars), so the one jumped to is the one marked
	const reading = scrollSpy(
		() => (view === 'files' ? diff.files.map((f) => f.id) : []),
		HEADER + 88
	);
	const headLabel = $derived(
		data.branch && data.branch !== 'HEAD' ? `HEAD · ${data.branch}` : 'HEAD'
	);
	const range = $derived(diff.selection?.range ?? null);
	const branchSel = $derived(diff.selection?.branch ?? null);
	const commit = $derived(diff.selection?.commit ?? null);
	const pr = $derived(diff.selection?.pr ?? null);

	// what `@` offers in every field typed in
	setMentions(() => ({
		files: diff.files.map((f) => f.newPath),
		people: pr ? peopleOn(pr) : []
	}));

	const tabs = $derived<{ value: View; label: string }[]>([
		...(pr ? [{ value: 'overview' as const, label: 'Overview' }] : []),
		{ value: 'files', label: 'Diff' },
		...(range
			? [
					{ value: 'guide' as const, label: 'Guide' },
					{ value: 'map' as const, label: 'Map' },
					{ value: 'explainer' as const, label: 'Visual explainer' }
				]
			: [])
	]);

	// each tab comes back scrolled where it was left, a long diff most of all. Whatever
	// a switch is for, a thread or a file, is done once the tab has drawn
	const scrolled = new Map<View, number>();
	let afterSwitch = $state.raw<{ to: View; then: () => void } | null>(null);
	function switchView(to: View, then?: () => void) {
		scrolled.set(view, scrollY);
		afterSwitch = { to, then: then ?? (() => scrollTo(0, scrolled.get(to) ?? 0)) };
		navigate({ view: to === defaultView ? null : to }, false, true);
	}
	$effect(() => {
		const next = afterSwitch;
		if (!next || view !== next.to || pending) return;
		afterSwitch = null;
		tick().then(next.then);
	});

	/** Shows a hunk in the diff, from the map. */
	function jumpToHunk(id: string) {
		const found = findHunk(diff.files, id);
		if (found) switchView('files', () => reveal(hunkSpan(id, 0, found.hunk.lines.length - 1)));
	}

	/** Goes to a review comment's thread, in the diff where every thread has its lines. */
	function jump(thread: ReviewThread) {
		if (view === 'files') jumpToThread(thread, diff.files);
		else switchView('files', () => jumpToThread(thread, diff.files));
	}

	// the repo's open pull requests, for the picker on a pull request and to tell which worktree
	// has which checked out, asked of gh after the page is up, it takes a moment. Undefined till
	// then, null without gh, a sign in or a GitHub remote. Held while it's on screen, so a page
	// loaded again asks again
	const main = $derived(data.main ?? data.repo);
	const prsQuery = $derived(getPullRequests(main));
	const prs = $derived<PrSummary[] | null | undefined>(prsQuery.error ? null : prsQuery.current);
	const trees = $derived(followWorktrees({ repo: main, fetch: false }).current?.worktrees);

	/** where the page is, for the title strip's tabs */
	const place = $derived<Place>(
		data.mode !== 'pr'
			? { kind: 'tree', path: data.repo }
			: /^[1-9]\d*$/.test(data.inputs.pr)
				? { kind: 'pr', number: Number(data.inputs.pr), root: data.repo }
				: { kind: 'prs' }
	);
	/** the worktree's own pull request, the last of its modes */
	const ownPr = $derived.by(() => {
		const tree = trees?.find((t) => t.path === data.repo);
		const linked = tree ? linkedPr(tree, prs) : null;
		// read in a worktree, a pull request is that worktree's, before the list says so too
		return linked?.number ?? (place.kind === 'pr' && data.repo !== main ? place.number : null);
	});
	/** a pull request read without a worktree: nothing to run, no modes but its own */
	const readOnly = $derived(place.kind === 'pr' && ownPr !== place.number);

	/** the worktree the diff is in, where its agents run */
	const tree = $derived(
		place.kind !== 'prs' && !readOnly ? trees?.find((t) => t.path === data.repo) : undefined
	);
	/** the worktree's session that needs you, works, or is done unread */
	const speaking = $derived(tree ? loudest(tree.sessions) : null);
	/** the session followed last in each worktree, here or on the Agents page */
	let lastSessions = $state(readJson<Record<string, string>>(LAST_SESSION_KEY, {}));
	function follow(id: string) {
		lastSessions = { ...readJson<Record<string, string>>(LAST_SESSION_KEY, {}), [data.repo]: id };
		writeJson(LAST_SESSION_KEY, lastSessions);
	}
	/** the worktree's sessions to pick from in the agent panel */
	const openSessions = $derived(tree?.sessions.filter((s) => s.open) ?? []);
	/** the agent panel's session: the one followed last in the worktree, else the one speaking */
	const followed = $derived(
		openSessions.find((s) => s.id === lastSessions[data.repo]) ??
			speaking ??
			openSessions[0] ??
			null
	);
	/** Shows lines, or a file, in the diff, from the files view when another is on screen. */
	const showInDiff = (anchor: Anchor) =>
		view === 'files' || view === 'guide'
			? revealAnchor(anchor)
			: switchView('files', () => revealAnchor(anchor));
	/** the agent panel on the session, else on the chats about this diff */
	let inSession = $state(true);
	// a chat opened leaves the session, lines picked go to whichever the panel shows
	$effect(() => {
		if (threads.open) inSession = false;
	});
	const docking = $derived(inSession ? followed : null);
	$effect(() => {
		threads.into = docking ? `session:${docking.id}` : null;
	});

	const worktreeName = (number: number) => worktreeOfPr(number, trees, prs)?.branch ?? null;

	// a pull request read in the main checkout that has a worktree of its own, opened before the
	// worktrees were read or checked out since from a terminal, moves there
	$effect(() => {
		if (place.kind !== 'pr' || data.repo !== main) return;
		const tree = worktreeOfPr(place.number, trees, prs);
		if (tree && tree.path !== main)
			goto(url({ repo: tree.path }), { replaceState: true, keepFocus: true });
	});

	/** A pull request, in the worktree it's checked out in, else read in the main checkout. */
	function prUrl(number: number) {
		const repo = worktreeOfPr(number, trees, prs)?.path ?? main;
		return url({ repo, pr: String(number), view: null }, true);
	}

	/** the pull request being checked out, and why the last one couldn't be, on its own page */
	let checkingOut = $state<number | null>(null);
	let checkoutFailure = $state<{ at: string; text: string } | null>(null);
	/**
	 * Checks the pull request out in a worktree of its own, its tab becoming the worktree's, and
	 * goes there unless you've moved on meanwhile.
	 */
	async function checkOut(number: number) {
		const at = page.url.href;
		checkingOut = number;
		checkoutFailure = null;
		try {
			const path = await checkoutPr({ repo: main, number });
			checkedOut(main, number, path);
			if (page.url.href === at)
				await goto(url({ repo: path }), { keepFocus: true, noScroll: true });
		} catch (e) {
			checkoutFailure = { at, text: errorText(e) };
		} finally {
			checkingOut = null;
		}
	}
	/** the PRs to pick from, with the one on screen when it isn't open anymore */
	const prChoices = $derived(
		pr && !prs?.some((p) => p.number === pr.number)
			? [
					{
						...pr,
						updatedAt: '',
						reviewDecision: null,
						mine: false,
						requested: false,
						reviewed: null
					},
					...(prs ?? [])
				]
			: (prs ?? [])
	);
	// the open pull requests as last seen here, the list or the picker, shown while the list
	// is opened again
	let seenPrs = $state.raw<{ repo: string; prs: PrSummary[] } | null>(null);
	$effect(() => {
		const list = diff.prs ?? prs;
		// while the next diff streams in, what's shown can be another repo's
		if (list && !pending) seenPrs = { repo: data.repo, prs: list };
	});

	const lane = $derived(diff.lane);
	/** the lane's commits oldest first, what came before it included */
	const sequence = $derived(lane ? [...lane.earlier].reverse().concat(lane.commits) : []);
	const at = $derived(commit ? sequence.findIndex((c) => sameSha(c.sha, commit.sha)) : -1);
	/** where the commit sits among the branch's own, 1-based, null when it's earlier */
	const position = $derived.by(() => {
		if (!lane || at < 0) return null;
		const own = at - lane.earlier.length;
		return own >= 0 ? { index: own + 1, total: lane.commits.length } : null;
	});

	// stepping through history one commit at a time, along the lane when there
	// is one. Without, older follows the first parent and newer is the newest
	// known commit whose first parent this is
	const older = $derived(at > 0 ? sequence[at - 1].sha : (commit?.parents[0] ?? null));
	const newer = $derived.by(() => {
		if (!commit) return null;
		if (at >= 0) return sequence[at + 1]?.sha ?? null;
		const child = (c: { parents: string[] }) => c.parents[0] && sameSha(c.parents[0], commit.sha);
		// past the listed commits of a lane, only a way back onto that lane, never onto
		// whichever other branch happened to commit on top of this one last
		if (lane) return sequence.find(child)?.sha ?? null;
		return data.commits.find(child)?.sha ?? null;
	});

	/** position of the narrowed span within the branch, 1-based */
	const span = $derived.by(() => {
		if (!branchSel?.first || !branchSel.last) return null;
		const first = branchSel.commits.findIndex((c) => c.sha === branchSel.first) + 1;
		const last = branchSel.commits.findIndex((c) => c.sha === branchSel.last) + 1;
		return { first, last, total: branchSel.commits.length };
	});

	/** the guide dialog: to pick what a guide covers, or for the span on screen */
	let dialog = $state<'pick' | 'onscreen' | null>(null);
	/** a guide is a way of viewing the diff on screen, writing one shouldn't pick it again */
	const guideHere = () => (dialog = range ? 'onscreen' : 'pick');
	/** the guide being written is for what's on screen, its progress stands in for the guide */
	const guidingHere = $derived(!!range && guideJob.covers(data.repo, range.from, range.to));
	// the page forgets a guide being written when it reloads, the server doesn't: the guide tab
	// asks, and follows it again. Once per range, a run that just ended isn't picked up again
	let askedRunning = '';
	$effect(() => {
		if (view !== 'guide' || diff.guide || !range || guideJob.running) return;
		const repo = data.repo;
		const key = `${repo}\0${range.from}..${range.to}`;
		if (askedRunning === key) return;
		askedRunning = key;
		const ondone = openIfStill(openGuide);
		getRange({ repo, start: range.from, stop: range.to }).then(
			(found) => {
				if (found.running && !guideJob.running)
					guideJob.follow(
						{ repo, start: found.start, stop: found.stop },
						found.commits.length,
						ondone
					);
			},
			() => {}
		);
	});

	// questions to Claude about lines of the diff on screen. A range is named by the
	// shas the page resolved, so the server files them where the page load found them
	const threads = new Threads(() => ({
		repo: data.repo,
		from: diff.selection?.range?.from ?? diff.selection?.from ?? '',
		to: diff.selection?.range?.to ?? '',
		scope: diff.scope ?? 'worktree',
		threads: diff.threads,
		files: diff.files,
		pr: diff.selection?.pr?.number,
		branch: diff.selection?.branch?.first ? undefined : diff.selection?.branch?.name,
		prId: diff.selection?.pr?.id,
		pending: !!diff.selection?.pr?.pendingReviewId,
		avatar: diff.selection?.pr?.viewerAvatar
	}));
	const chats = $derived(diff.scope !== null && diff.selection !== null ? threads : undefined);
	/** the agent panel docked at the right, beside the diff */
	const docked = $derived(!!chats?.panel && !chats.expanded);
	let panelWidth = $state<number | null>(storedSize(PANEL_KEY));
	const dock = $derived(docked ? (panelWidth ?? PANEL_DEFAULT) : 0);

	// answers still being written when the page loaded carry on streaming
	$effect(() => {
		if (chats) threads.resume();
	});

	// lines picked in a diff that's no longer on screen can't be asked about
	$effect(() => {
		const hunk = threads.draft?.span?.hunk;
		if (hunk && !diff.files.some((f) => f.hunks.some((h) => h.id === hunk))) threads.draft = null;
	});

	// the split between commits and files in the sidebar, kept in this browser only
	const SPLIT_KEY = 'sidebar-commits-height';
	let commitsPanel = $state<HTMLElement>();
	let commitsHeight = $state<number | null>(storedSize(SPLIT_KEY));

	// navigating, or on the page while its diff streams in
	const loading = slow(() => !!navigating.to || pending);
	// the pull request being opened, while it loads too
	const headed = $derived(Number((navigating.to?.url ?? page.url).searchParams.get('pr')) || null);
	// the open pull requests to pick from being opened, or streaming in: the list as last
	// seen shows at once, not a diff
	const loadingList = $derived.by(() => {
		const to = navigating.to?.url ?? page.url;
		return to.searchParams.get('pr') === '' && (pickingPr ? pending : !!navigating.to);
	});
	// from one pull request's overview to another the list beside it stays, only the pull
	// request shows itself loading
	const keepPrList = $derived(view === 'overview' && !!pr && headed !== null);
	// a pull request picked from the list, its skeleton at once instead of the list lingering
	const openingPr = $derived(
		headed !== null && diff.mode === 'pr' && !pr && (!!navigating.to || pending)
	);

	// warm the neighbouring commits so stepping with [ and ] is instant. SvelteKit keeps
	// one preload at a time, so the next commit is preloaded and the server just warms
	// up for the previous one, stepping through a branch mostly goes forward
	$effect(() => {
		if (data.mode !== 'commit') return;
		if (newer) preloadData(url(commitParams(newer)));
		if (older) {
			const params = url(commitParams(older)).slice(1);
			fetch(`${page.url.pathname.replace(/\/$/, '')}/__data.json?${params}`).catch(() => {});
		}
	});

	// switched in the browser only, so changing it never re-runs the diff
	// svelte-ignore state_referenced_locally
	let layout = $state(data.layout);
	// svelte-ignore state_referenced_locally
	let width = $state(data.width);
	// svelte-ignore state_referenced_locally
	let prView = $state(data.prView);
	// the sidebar beside a pull request shows all of them, whatever the picker was left on
	let sideView = $state<PrView>('all');

	// a split diff beside the question panel needs a wide screen. Narrower, it reads
	// unified while the panel is open, unless split is picked again meanwhile
	/** the room split needs beside the panel, a knob for small screens */
	const SPLIT_BESIDE_PANEL = 1200;
	let innerWidth = $state(0);
	let splitAnyway = $state(false);
	$effect(() => {
		if (!dock) splitAnyway = false;
	});
	const shownLayout = $derived(
		layout === 'split' && dock && !splitAnyway && innerWidth - dock < SPLIT_BESIDE_PANEL
			? 'unified'
			: layout
	);

	const repoGuides = $derived(data.guides.filter((g) => g.repo === data.repo));

	// the dialog starts from what is on screen: the branch or commit, else the range
	const dialogInitial = $derived.by(() => {
		const onBranch = branchSel ?? (lane?.base ? lane : null);
		const sha = commit && lane?.commits.find((c) => sameSha(c.sha, commit.sha))?.sha;
		return {
			tab: onBranch || !range ? ('branch' as const) : ('range' as const),
			branch: onBranch?.name ?? suggestedBranch(),
			first: branchSel?.first ?? sha ?? null,
			last: branchSel?.last ?? sha ?? null,
			start: range?.from ?? 'HEAD~1',
			stop: range?.to ?? 'HEAD'
		};
	});

	const COMPARE_KEYS = ['from', 'to', 'branch', 'commits', 'commit', 'on', 'pr'];

	/** The url with `next` applied, `reset` drops the current comparison first. */
	function url(next: Record<string, string | null>, reset = false) {
		// from where a navigation still loading is headed, so a second pick doesn't undo the first
		const params = new URLSearchParams((navigating.to?.url ?? page.url).searchParams);
		if (reset) COMPARE_KEYS.forEach((key) => params.delete(key));
		for (const [key, value] of Object.entries(next)) {
			if (value) params.set(key, value);
			else params.delete(key);
		}
		return `?${params}`;
	}

	/** `noScroll` stays where the page is, for another look at the same diff */
	function navigate(next: Record<string, string | null>, reset = false, noScroll = false) {
		goto(url(next, reset), { keepFocus: true, noScroll });
	}

	/** Another commit on the same lane, pinned so stepping never wanders onto another branch. */
	function commitParams(sha: string) {
		return { commit: sha, on: lane?.name ?? (data.inputs.on || null) };
	}

	/** The commits in the sidebar: the branch being compared, or the lane of a single commit. */
	const sidebar = $derived.by(() => {
		if (branchSel) {
			const { name, commits, first, last } = branchSel;
			return { name, commits, first, last, whole: true };
		}
		if (!lane || !commit) return null;
		const sha = lane.commits.find((c) => sameSha(c.sha, commit.sha))?.sha ?? null;
		return { ...lane, first: sha, last: sha, whole: lane.base !== null };
	});

	/** One commit, a span or the whole branch, whichever mode fits what was picked. */
	function pickCommits(first: string | null, last: string | null) {
		if (!sidebar) return;
		const name = sidebar.name;
		if (!first || !last) navigate({ branch: name, view: null }, true);
		else if (first === last) navigate({ commit: first, on: name, view: null }, true);
		// the default branch has no whole-branch view to narrow, a range covers it
		else if (!sidebar.whole) {
			const [a, b] = [first, last].sort(
				(x, y) =>
					sidebar.commits.findIndex((c) => c.sha === x) -
					sidebar.commits.findIndex((c) => c.sha === y)
			);
			navigate({ from: `${a}^`, to: b, view: null }, true);
		} else navigate({ branch: name, commits: `${first}..${last}`, view: null }, true);
	}

	// a single commit is part of Branch, reached from the branch's commit list
	/** PR mode without one picked, the list of open ones to pick from */
	const pickingPr = $derived(data.mode === 'pr' && !data.inputs.pr);
	const hasViewNavigation = $derived(ready && !pickingPr && !loadingList && !diff.error);
	/** the page header and, for an open comparison, the 44px shared view strip */
	const stickyTop = $derived(hasViewNavigation ? HEADER + 44 : HEADER);
	const tab = $derived<Tab>(data.mode === 'commit' ? 'branch' : data.mode);

	/** The checked-out branch, or the most recent one that isn't the base. */
	function suggestedBranch(): string {
		if (data.branch && data.branch !== 'HEAD' && data.branch !== data.defaultBase) {
			return data.branch;
		}
		const other = data.branches.find((b) => b.kind === 'local' && b.name !== data.defaultBase);
		return other?.name ?? data.branch ?? 'HEAD';
	}

	function setMode(mode: Tab) {
		if (mode === tab) return;
		if (mode === 'agents') goto(`/agents?${new URLSearchParams({ repo: main, cwd: data.repo })}`);
		else if (mode === 'branch') navigate({ branch: suggestedBranch(), view: null }, true);
		else if (mode === 'pr' && ownPr) navigate({ pr: String(ownPr), view: null }, true);
		else if (mode === 'range')
			navigate({ from: range?.from ?? 'HEAD~1', to: range?.to ?? 'HEAD', view: null }, true);
		else navigate({ view: null }, true);
	}

	// [ and ] step to the older and newer commit
	function onkeydown(event: KeyboardEvent) {
		if (data.mode !== 'commit' || event.metaKey || event.ctrlKey || event.altKey) return;
		if (typing(event)) return;
		if (event.key === '[' && older) navigate(commitParams(older));
		if (event.key === ']' && newer) navigate(commitParams(newer));
	}

	function setChanges(mode: typeof data.changeMode) {
		// remembered for the next visit, the url keeps it shareable
		remember('changes', mode);
		// always explicit: dropping it for lines leaves the url unchanged when the cookie said tokens
		navigate({ changes: mode }, false, true);
	}

	function openGuide(start: string, stop: string) {
		// stay on the branch or pull request when the guide covers what is on screen, loading
		// again for a guide just written
		if (range && sameSha(range.from, start) && sameSha(range.to, stop)) {
			goto(url({ view: 'guide' }), { keepFocus: true, invalidateAll: true });
		} else navigate({ from: start, to: stop, view: 'guide' }, true);
	}
</script>

<svelte:head>
	<title>{repoName(data.repo)} · sloppy diff</title>
</svelte:head>

<svelte:window {onkeydown} bind:innerWidth />

<div class={['min-h-screen font-sans', width === 'full' && 'full-width']}>
	<header class="sticky top-0 z-20 bg-canvas">
		<WorktreeStrip {main} {place} />
		<!-- the mode bar: how the worktree on screen is looked at, no line under it, the panels
		     floating up to it -->
		<div class="flex h-11 items-center gap-1.5 px-3 min-[1351px]:gap-2 min-[1351px]:px-4">
			{#if data.branches.length}
				{#if !readOnly && place.kind !== 'prs'}
					<div class="shrink-0">
						<SegmentedControl
							options={modes(ownPr)}
							value={tab}
							onchange={setMode}
							label="Agents and comparisons"
						/>
					</div>
				{/if}

				<div class="flex min-w-0 flex-1 items-center gap-1.5">
					{#if data.mode === 'branch'}
						<RefPicker
							compact
							label="branch"
							value={data.inputs.branch}
							fallback=""
							branches={data.branches}
							commits={data.commits}
							only={['branches']}
							placeholder="Filter branches"
							onselect={(branch) => navigate({ branch, commits: null })}
						/>
						{#if branchSel}
							<!-- found from the history, a different base is a range -->
							<span
								class="flex h-8 min-w-0 items-center gap-1.5 px-1 text-[11.5px] text-muted"
								title={branchSel.merged
									? `Merged into ${branchSel.base}, shown against where it split off before the merge`
									: `Where ${branchSel.name} split off ${branchSel.base}, found from the history`}
							>
								<span class="shrink-0 text-faint">from</span>
								<span class="truncate font-mono text-fg">{branchSel.base}</span>
								<span class="shrink-0 font-mono text-accent">{branchSel.mergeBase.slice(0, 7)}</span
								>
								{#if branchSel.merged}
									<span
										class="rounded-sm border border-line px-1 text-[10px] font-medium text-muted"
										>merged</span
									>
								{/if}
							</span>
						{/if}
						{#if span}
							<Button
								variant="tint"
								size="sm"
								title="Show the whole branch"
								onclick={() => navigate({ commits: null })}
							>
								{span.first === span.last
									? `commit ${span.first}`
									: `commits ${span.first}–${span.last}`} of {span.total}
								<svg
									viewBox="0 0 16 16"
									class="size-3"
									fill="none"
									stroke="currentColor"
									stroke-width="1.75"
									stroke-linecap="round"><path d="m4.5 4.5 7 7M11.5 4.5l-7 7" /></svg
								>
							</Button>
						{/if}
					{:else if data.mode === 'commit'}
						<RefPicker
							compact
							label="branch"
							value={lane?.name ?? ''}
							fallback="on no branch"
							branches={data.branches}
							commits={[]}
							only={['branches']}
							placeholder="Filter branches"
							onselect={(branch) => navigate({ branch, view: null }, true)}
						/>
						<Button
							size="lg"
							icon
							title={older
								? 'Older commit  ['
								: commit
									? 'This is the first commit'
									: 'Pick a commit first'}
							aria-label="Older commit"
							disabled={!older}
							onclick={() => older && navigate(commitParams(older))}
						>
							<svg
								viewBox="0 0 16 16"
								class="size-3.5"
								fill="none"
								stroke="currentColor"
								stroke-width="1.75"
								stroke-linecap="round"
								stroke-linejoin="round"><path d="m10 3.5-4.5 4.5 4.5 4.5" /></svg
							>
						</Button>
						<RefPicker
							compact
							label="commit"
							value={data.inputs.commit}
							fallback=""
							branches={data.branches}
							commits={lane ? [...lane.commits].reverse() : data.commits}
							more={lane?.earlier}
							moreLabel={lane?.base ? `Earlier on ${lane.base}` : ''}
							only={lane ? ['commits'] : ['commits', 'branches', 'tags']}
							placeholder={lane
								? `Filter commits on ${lane.name}`
								: 'Filter commits, or pick a branch or tag'}
							onselect={(sha) => navigate(commitParams(sha))}
						/>
						<Button
							size="lg"
							icon
							title={newer
								? 'Newer commit  ]'
								: commit
									? lane
										? `The newest commit on ${lane.name}`
										: 'No newer commit on any branch'
									: 'Pick a commit first'}
							aria-label="Newer commit"
							disabled={!newer}
							onclick={() => newer && navigate(commitParams(newer))}
						>
							<svg
								viewBox="0 0 16 16"
								class="size-3.5"
								fill="none"
								stroke="currentColor"
								stroke-width="1.75"
								stroke-linecap="round"
								stroke-linejoin="round"><path d="m6 3.5 4.5 4.5L6 12.5" /></svg
							>
						</Button>
						{#if lane && at >= 0}
							{@const label = position
								? `commit ${position.index} of ${position.total}`
								: `before ${lane.name}, on ${lane.base}`}
							{#if lane.base}
								<Button
									variant="tint"
									size="sm"
									class="tabular-nums"
									title="Show the whole branch"
									onclick={() => navigate({ branch: lane.name, view: null }, true)}
								>
									{label}
									<svg
										viewBox="0 0 16 16"
										class="size-3"
										fill="none"
										stroke="currentColor"
										stroke-width="1.75"
										stroke-linecap="round"><path d="m4.5 4.5 7 7M11.5 4.5l-7 7" /></svg
									>
								</Button>
							{:else}
								<!-- the default branch has no whole-branch view to go back to -->
								<span class="px-1 text-[11.5px] text-muted tabular-nums">{label}</span>
							{/if}
						{/if}
					{:else if data.mode === 'pr'}
						<!-- the list of pull requests has nothing to compare against yet -->
						{#if pr}
							<RefPicker
								compact
								label="PR"
								value={data.inputs.pr}
								fallback=""
								branches={[]}
								commits={[]}
								prs={prChoices}
								only={['prs']}
								placeholder="Filter pull requests, or type a number"
								onselect={(number) => goto(prUrl(Number(number)), { keepFocus: true })}
							/>
						{/if}
						{#if readOnly && place.kind === 'pr'}
							{@const number = place.number}
							<!-- to run it, or have an agent work on it -->
							<Button
								size="lg"
								disabled={checkingOut !== null}
								title="A worktree of its own with gh pr checkout, set up as a new one is"
								onclick={() => checkOut(number)}
							>
								{#if checkingOut === number}<span
										class="size-3 animate-spin rounded-full border-[1.5px] border-current border-t-transparent"
									></span>Checking out…{:else}Check out{/if}
							</Button>
							{#if checkoutFailure?.at === page.url.href}
								<span
									class="min-w-0 truncate text-[11.5px] text-del"
									role="alert"
									title={checkoutFailure.text}>{checkoutFailure.text}</span
								>
							{/if}
						{/if}
					{:else if data.mode === 'range'}
						<RefPicker
							compact
							label="from"
							value={data.inputs.from}
							fallback="HEAD"
							branches={data.branches}
							commits={data.commits}
							onselect={(from) => navigate({ from })}
						/>
						<Button
							size="lg"
							icon
							title="Swap from and to"
							aria-label="Swap from and to"
							onclick={() => navigate({ from: data.inputs.to, to: data.inputs.from || 'HEAD' })}
						>
							<svg
								viewBox="0 0 16 16"
								class="size-3.5"
								fill="none"
								stroke="currentColor"
								stroke-width="1.5"
								stroke-linecap="round"
								stroke-linejoin="round"><path d="M2.5 5.5h10l-3-3M13.5 10.5h-10l3 3" /></svg
							>
						</Button>
						<RefPicker
							compact
							label="to"
							value={data.inputs.to}
							fallback=""
							branches={data.branches}
							commits={data.commits}
							onselect={(to) => navigate({ to })}
						/>
					{:else}
						<RefPicker
							compact
							label="vs"
							value={data.inputs.from}
							fallback={headLabel}
							branches={data.branches}
							commits={data.commits}
							onselect={(from) => navigate({ from })}
						/>
					{/if}
				</div>
			{/if}

			<div class="ml-auto flex shrink-0 items-center gap-2">
				{#if speaking}
					{@const st = signal(speaking)}
					<!-- the worktree's agent while it works or waits on you, back to it in one click -->
					<a
						class={buttonClass({ size: 'lg' })}
						href="/agents?{new URLSearchParams({
							repo: main,
							cwd: data.repo,
							session: speaking.id
						})}"
						title="{speaking.title}: {st.title}"
					>
						<span class={['size-1.5 rounded-full', st.glyph === 'check' ? 'bg-accent' : st.class]}
						></span>
						<span class="max-w-48 truncate">{speaking.title}</span>
					</a>
				{/if}
				{#if diff.files.length > 0}
					<div class="flex items-center gap-3 font-mono text-[11px] text-muted tabular-nums">
						<span>{diff.files.length} {diff.files.length === 1 ? 'file' : 'files'}</span>
						<span>
							<span class="text-add">+{totals.additions}</span>
							<span class="text-del">−{totals.deletions}</span>
						</span>
					</div>
				{/if}
				<button
					type="button"
					class="flex h-8 items-center gap-1.5 rounded-full border border-faint bg-accent/8 px-3.5 text-[12px] font-medium text-accent shadow-raised hover:bg-accent/14 active:shadow-pressed"
					title={guideJob.running
						? 'Writing a guide, open to follow or cancel it'
						: guideJob.failure || 'Generate or open review guides'}
					onclick={() => (dialog = 'pick')}
				>
					{#if guideJob.running}
						<span
							class="size-3.5 animate-spin rounded-full border-[1.5px] border-accent border-t-transparent"
							aria-label="Writing a guide"
						></span>
					{:else}
						<svg
							viewBox="0 0 16 16"
							class="size-3.5"
							fill="none"
							stroke="currentColor"
							stroke-width="1.5"
							stroke-linecap="round"
							stroke-linejoin="round"
							><path
								d="M8 2.5 9.3 6.2 13 7.5 9.3 8.8 8 12.5 6.7 8.8 3 7.5l3.7-1.3zM12.5 11.5l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5z"
							/></svg
						>
					{/if}
					Guides
					{#if guideJob.failure && !guideJob.running}
						<span class="size-1.5 rounded-full bg-del" aria-label="The last guide failed"></span>
					{/if}
					{#if repoGuides.length}
						<span
							class="grid h-4 min-w-4 place-items-center rounded-full bg-accent px-1 text-[10px] text-surface tabular-nums"
							title="{repoGuides.length} saved for this repo">{repoGuides.length}</span
						>
					{/if}
				</button>
				<AgentPicker />
			</div>
		</div>
	</header>

	<!-- Every comparison view shares this position, including views without saved content: a
	     band of the page's own colour, the controls floating in it lined up with the diffs and
	     what scrolls under it fading in. Between the panels in a view that has them (toolbar on
	     SidebarLayout), over the whole page in one that doesn't (band) -->
	{#snippet viewToolbar()}
		<nav aria-label="Review views" class="h-full bg-canvas px-2">
			<div class="page-column relative flex h-full items-center">
				{@render viewTabs()}
				{#if view === 'files' || (view === 'guide' && diff.guide)}
					<FindBar />
				{/if}
				<div class="ml-auto flex shrink-0 items-center">
					{#if view === 'overview' && pr}
						<a
							class="text-[12px] text-muted hover:text-fg"
							href={pr.url}
							target="_blank"
							rel="noopener noreferrer">Open on GitHub ↗</a
						>
					{:else if view === 'files' || (view === 'guide' && diff.guide)}
						<ChangesToolbar
							mode={data.changeMode}
							summary={diff.changes}
							onchange={setChanges}
							bind:layout={
								() => shownLayout,
								(next) => {
									layout = next;
									splitAnyway = next === 'split';
								}
							}
							bind:width
						/>
					{/if}
				</div>
				{#if view === 'files' && pr?.threads.length}
					<ReviewNav threads={pr.threads} files={diff.files} />
				{/if}
				{#if chats && (view === 'files' || view === 'overview' || (view === 'guide' && diff.guide))}
					<!-- the agent panel: every chat about this diff, and a new one about the whole change -->
					<Button
						class="ml-3"
						pressed={threads.panel}
						title="{threads.panel ? 'Close' : 'Open'} the agent panel  q"
						aria-pressed={threads.panel}
						onclick={() => (threads.panel ? threads.close() : threads.show())}
					>
						{#if threads.running}
							<span class="spin size-3 rounded-full border-[1.5px] border-ink-soft/40 border-t-ink"
							></span>
							{threads.running} answering
						{:else}
							Agent
							{#if threads.list.length}
								<span class="text-faint tabular-nums">{threads.list.length}</span>
							{/if}
						{/if}
					</Button>
				{/if}
			</div>
		</nav>
	{/snippet}

	{#snippet band()}
		{#if hasViewNavigation}
			<div class="sticky z-[19] h-11" style:top="{HEADER}px">
				{@render viewToolbar()}
				<!-- what scrolls under the bar fades into it rather than being cut off -->
				<div
					class="pointer-events-none absolute inset-x-0 top-full h-4 bg-linear-to-b from-canvas to-transparent"
				></div>
			</div>
		{/if}
	{/snippet}

	<!-- tabs are a way around, no box: the settings beside them have one -->
	{#snippet viewTabs()}
		{#if tabs.length > 1}
			<SegmentedControl options={tabs} value={urlView} onchange={switchView} label="View">
				{#snippet after(option)}
					{#if option.value === 'guide' && diff.guide}
						<span class="size-1.5 rounded-full bg-accent" title="A guide exists for this range"
						></span>
					{/if}
				{/snippet}
			</SegmentedControl>
		{/if}
	{/snippet}

	{#snippet chatsPanel()}
		{#if chats && docking}
			<!-- the worktree's session, as on the Agents page, back to it and the chats as a chat's -->
			<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
			<aside
				data-chat-dock
				class="flex min-h-0 flex-1 flex-col"
				aria-label="Agent"
				onkeydown={(event) => {
					if (event.key !== 'Escape') return;
					event.preventDefault();
					const field = (event.target as HTMLElement).closest('[contenteditable]');
					if (field) (field as HTMLElement).blur();
					else threads.close();
				}}
			>
				<ChatHeader
					title={docking.title}
					detail={[tree?.branch, signal(docking).title].filter(Boolean).join(' · ')}
					onback={() => {
						inSession = false;
						threads.back();
					}}
					expand={{
						title: 'Open it on the Agents page',
						href: `/agents?${new URLSearchParams({ repo: main, cwd: data.repo, session: docking.id })}`
					}}
					onclose={() => threads.close()}
				/>
				{#key docking.id}
					<SessionView
						docked
						repo={main}
						id={docking.id}
						branch={tree?.branch ?? data.repo}
						review=""
						attach={(text) => {
							const key = `session:${docking.id}`;
							const message = withPicked(diff.files, threads.attached[key] ?? [], text);
							delete threads.attached[key];
							return message;
						}}
						onfork={follow}
						onjump={showInDiff}
						files={diff.files}
					>
						{#snippet attached()}
							<AddedLines threads={chats} id="session:{docking.id}" onjump={showInDiff} />
						{/snippet}
					</SessionView>
				{/key}
			</aside>
		{:else if chats}
			<ChatsLens
				threads={chats}
				files={diff.files}
				guide={view === 'guide' ? diff.guide : null}
				docked
				sessions={openSessions.map((s) => ({
					id: s.id,
					title: s.title,
					status: signal(s).title,
					dot: signal(s).glyph === 'check' ? 'bg-accent' : signal(s).class
				}))}
				onsession={(id) => {
					follow(id);
					inSession = true;
				}}
				onshow={showInDiff}
			/>
		{/if}
	{/snippet}

	{#snippet nothing()}
		<p class="text-[13px] font-medium">No changes</p>
		<p class="mt-1 text-[12px] text-muted">
			{#if branchSel}
				<span class="font-mono">{branchSel.name}</span> has no changes since
				<span class="font-mono">{branchSel.base}</span>.
			{:else if commit}
				<span class="font-mono">{commit.sha}</span> changes no files.
			{:else if diff.mode === 'worktree'}
				Nothing uncommitted.
			{:else}
				The two revisions are identical.
			{/if}
		</p>
	{/snippet}

	{#snippet saved()}
		{#if data.guides.length}
			<div class="mt-6 w-full max-w-md rounded-2xl border border-line bg-surface p-2 text-left">
				<p class="px-2 pt-1 pb-1.5 text-[10.5px] font-medium tracking-wide text-faint uppercase">
					Saved guides
				</p>
				<SavedGuides guides={data.guides} repo={data.repo} />
			</div>
		{/if}
	{/snippet}

	{#if loadingList || (pickingPr && !openingPr && (pending || !diff.error))}
		<!-- the list as last seen meanwhile, loading while gh lists them the first time -->
		<PrList
			prs={loadingList
				? seenPrs?.repo === data.repo
					? seenPrs.prs
					: undefined
				: pending
					? undefined
					: diff.prs}
			bind:view={prView}
			href={prUrl}
			worktree={worktreeName}
		/>
	{:else if openingPr}
		<!-- a pull request picked from the list, what the list knew of it at once -->
		<div class="p-4">
			<PrSkeleton
				summary={seenPrs?.repo === data.repo
					? seenPrs.prs.find((p) => p.number === headed)
					: undefined}
			/>
		</div>
	{:else if loading.current && (!ready || !keepPrList)}
		<!-- the next diff streaming in, once it takes long enough to notice -->
		<DiffSkeleton
			layout={shownLayout}
			{stickyTop}
			panelTop={HEADER}
			toolbar={hasViewNavigation ? viewToolbar : undefined}
		/>
	{:else if !ready}
		<!-- the first diff on arriving here, nothing until then rather than a skeleton gone at once -->
	{:else if diff.error}
		<div class="flex flex-col items-center px-4 py-24">
			<div class="w-full max-w-md rounded-2xl border border-line bg-surface p-5">
				<p class="flex items-center gap-2 text-[13px] font-medium">
					<span class="size-1.5 rounded-full bg-del"></span>
					Couldn't read a diff
				</p>
				<p class="mt-1.5 font-mono text-[12px] break-words text-muted">{diff.error}</p>
				{#if !data.branches.length}
					<p class="mt-3 text-[12px] text-faint">Pick one of the repositories on this machine:</p>
				{/if}
			</div>
			{#if !data.branches.length}
				<div
					class="mt-3 w-full max-w-md overflow-hidden rounded-2xl border border-line bg-surface text-left"
				>
					<RepoList
						current={data.repo}
						height="max-h-96"
						onpick={(repo) => goto(`?${new URLSearchParams({ repo })}`)}
					/>
				</div>
			{/if}
			{@render saved()}
		</div>
	{:else if diff.mode === 'pr' && !pr}
		{@render band()}
		<!-- the list left for another comparison, before the skeleton shows -->
		<PrList prs={diff.prs} bind:view={prView} href={prUrl} worktree={worktreeName} />
	{:else if view === 'explainer'}
		{@render band()}
		{#if range}
			{#key JSON.stringify([data.repo, range.from, range.to])}
				<ExplainerView
					repo={data.repo}
					start={range.from}
					stop={range.to}
					pr={pr?.number}
					hasChanges={diff.files.length > 0}
				/>
			{/key}
		{:else}
			<div class="flex flex-col items-center px-4 py-24 text-center">
				<p class="text-[13px] font-medium">Pick a committed change to explain</p>
				<p class="mt-1 max-w-sm text-[12px] text-muted">
					Choose a branch, commit, range or pull request to create a visual explainer.
				</p>
			</div>
		{/if}
	{:else if view === 'map' && range}
		{@render band()}
		{#key JSON.stringify([data.repo, range.from, range.to])}
			<ChangeMapView
				repo={data.repo}
				start={range.from}
				stop={range.to}
				files={diff.files}
				layout={shownLayout}
				onjump={jumpToHunk}
			/>
		{/key}
	{:else if view === 'guide' && diff.guide}
		<GuideView
			guide={diff.guide}
			files={diff.files}
			{stickyTop}
			panelTop={HEADER}
			toolbar={viewToolbar}
			layout={shownLayout}
			{virtualize}
			threads={chats}
			review={pr?.threads}
			panel={docked ? chatsPanel : undefined}
			onpanelclose={() => chats?.close()}
			bind:panelWidth
			onregenerate={guideHere}
		/>
	{:else if view === 'guide' && guidingHere && (guideJob.running || guideJob.done)}
		{@render band()}
		<div class="mx-auto flex w-[36rem] max-w-full flex-col gap-4 px-4 py-12">
			<GuideRunning />
			<div class="flex items-center justify-between gap-2">
				<p class="text-[11.5px] text-faint">It keeps going while you look elsewhere.</p>
				<Button variant="danger" size="lg" class="font-medium" onclick={() => guideJob.cancel()}
					>Cancel</Button
				>
			</div>
		</div>
	{:else if view === 'guide'}
		{@render band()}
		<div class="flex flex-col items-center px-4 py-24 text-center">
			{#if pr}
				<p class="text-[13px] font-medium">No guide for this pull request yet</p>
				<p class="mt-1 max-w-sm text-[12px] text-muted">
					Your selected agent can split its changes into sections to review in order.
				</p>
			{:else}
				<p class="text-[13px] font-medium">No guide for this range yet</p>
				<p class="mt-1 max-w-sm text-[12px] text-muted">
					Your selected agent can split these changes into sections to review in order. Guides are
					saved per commit range, a branch keeps its guide through new commits and rebases.
				</p>
			{/if}
			<Button variant="solid" size="lg" class="mt-4" onclick={guideHere}>Generate a guide</Button>
			{#if guidingHere && guideJob.failure}
				<p class="mt-3 flex items-center gap-1.5 text-[12px] text-del">
					<span class="size-1.5 rounded-full bg-del"></span>{guideJob.failure}
				</p>
			{/if}
			<!-- other ranges' guides are a way elsewhere, a pull request is what's being reviewed -->
			{#if !pr}{@render saved()}{/if}
		</div>
	{:else if diff.files.length === 0 && !sidebar}
		{@render band()}
		<div class="flex flex-col items-center px-4 py-24 text-center">
			{@render nothing()}
			{@render saved()}
		</div>
	{:else}
		{#snippet fileSidebar()}
			{#if sidebar}
				<!-- sized to its content until the handle below is dragged -->
				<div
					bind:this={commitsPanel}
					class={[
						'flex min-h-0 shrink-0 flex-col',
						// a remembered height still leaves the files room in a smaller window
						commitsHeight === null ? 'max-h-[40%]' : 'max-h-[calc(100%-6rem)]'
					]}
					style:height={commitsHeight === null ? null : `${commitsHeight}px`}
				>
					<!-- one list for both modes: a single commit, a span or the whole branch -->
					<CommitList
						fill
						commits={sidebar.commits}
						first={sidebar.first}
						last={sidebar.last}
						name={sidebar.name}
						canShowAll={sidebar.whole}
						onselect={pickCommits}
					/>
				</div>
				<ResizeHandle
					bind:size={commitsHeight}
					key={SPLIT_KEY}
					panel={commitsPanel}
					label="Resize the commit and file lists"
				/>
			{/if}
			<!-- the list scrolls inside, its header stays put -->
			<div class="flex min-h-0 flex-1 flex-col">
				<FileList files={diff.files} current={reading.current} />
			</div>
		{/snippet}
		{#snippet fileRail()}
			<!-- each file's status, to jump to it -->
			{#each diff.files as file (file.id)}
				{@const here = file.id === reading.current}
				<a
					href="#{file.id}"
					class={[
						'grid shrink-0 place-items-center rounded-full p-1 hover:bg-subtle',
						here && 'bg-subtle ring-1 ring-muted'
					]}
					aria-current={here ? 'location' : undefined}
					aria-label={displayPath(file)}
					data-tip={displayPath(file)}><StatusBadge status={file.status} /></a
				>
			{/each}
		{/snippet}
		<!-- the overview is about the pull request, not its files: the others are beside it,
		     to move between, in a sidebar of their own a little wider -->
		{#snippet prSidebar()}
			<PrList
				compact
				{prs}
				current={headed ?? pr?.number}
				bind:view={sideView}
				href={prUrl}
				worktree={worktreeName}
			/>
		{/snippet}
		<SidebarLayout
			layout={view === 'overview' ? 'unified' : shownLayout}
			chars={columnsOf(diff.files)}
			{stickyTop}
			panelTop={HEADER}
			toolbar={viewToolbar}
			aside={view === 'overview' ? prSidebar : fileSidebar}
			rail={view === 'overview' ? undefined : fileRail}
			sizeKey={view === 'overview' ? 'pr-sidebar-width' : undefined}
			defaultWidth={view === 'overview' ? 340 : undefined}
			panel={docked ? chatsPanel : undefined}
			onpanelclose={() => chats?.close()}
			bind:panelWidth
		>
			<main class="flex min-w-0 flex-col gap-4 px-2 pt-2 pb-24">
				{#if view === 'overview' && pr}
					{#if loading.current}
						<PrSkeleton />
					{:else}
						<PrOverview {pr} onjump={jump} reply={threads.replying} files={diff.files} />
					{/if}
				{:else}
					{#if commit}
						<CommitCard {commit} />
					{/if}
					{#each diff.files as file (file.id + file.newPath)}
						<FileDiff
							{file}
							layout={shownLayout}
							{virtualize}
							threads={chats}
							review={pr?.threads}
							remember={data.repo}
							floating
							source={diff.selection
								? { repo: data.repo, rev: diff.selection.range?.to ?? '' }
								: undefined}
						/>
					{:else}
						<!-- the commit list stays, so an empty commit is one step on the way -->
						<div class="flex flex-col items-center py-16 text-center">{@render nothing()}</div>
					{/each}
				{/if}
			</main>
		</SidebarLayout>
	{/if}
</div>

{#if chats}
	<!-- the question composer, the peek on markers and the lens, one of each for the page -->
	<ChatsLayer threads={chats} files={diff.files} guide={view === 'guide' ? diff.guide : null} />
{/if}

{#if dialog}
	<GuideDialog
		repo={data.repo}
		initial={dialogInitial}
		guides={data.guides}
		branches={data.branches}
		commits={data.commits}
		canGenerate={data.commits.length > 0}
		onopen={openGuide}
		onscreen={dialog === 'onscreen'}
		pr={dialog === 'onscreen' ? pr?.number : undefined}
		onclose={() => (dialog = null)}
	/>
{/if}

<style>
	.spin {
		animation: spin 0.8s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
