import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import type { Suggestion } from '$lib/chats/types';
import type {
	CheckOutcome,
	Checks,
	MergeMethod,
	MergeState,
	PrComment,
	PrSummary,
	PullRequest,
	Reviewer,
	ReviewState,
	ReviewThread
} from '$lib/pr/types';
import { sameSha } from '$lib/refs';
import { prsKey, recentRead, revalidatePr } from './cache';
import { mergeBase, resolveCommit } from './git';
import { githubMarkdown } from './github-markdown';
import { logged } from './log';

const exec = promisify(execFile);

/** gh run in the repo, it finds the GitHub repository from its remotes. `input` goes in on stdin. */
async function gh(root: string, args: string[], input?: string): Promise<string> {
	try {
		const run = exec('gh', args, { cwd: root, maxBuffer: 64 * 1024 * 1024 });
		run.child.stdin?.end(input);
		const { stdout } = await logged('gh', args.join(' '), run);
		return stdout;
	} catch (error) {
		if ((error as { code?: string }).code === 'ENOENT') {
			throw new Error('Pull requests need gh, the GitHub CLI: https://cli.github.com');
		}
		throw error;
	}
}

async function git(root: string, args: string[]): Promise<string> {
	const { stdout } = await logged(
		'git',
		`${args.join(' ')} in ${root}`,
		exec('git', ['-C', root, ...args])
	);
	return stdout;
}

/**
 * git fetch with gh's login, the one the pr list already works with. git's own may have
 * none for GitHub, and without a terminal to prompt it fails instead of hanging the request
 */
async function gitFetch(root: string, args: string[]): Promise<string> {
	const { stdout } = await exec(
		'git',
		[
			'-C',
			root,
			'-c',
			'credential.helper=',
			'-c',
			'credential.helper=!gh auth git-credential',
			'fetch',
			...args
		],
		{ env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } }
	);
	return stdout;
}

/** A pull request number from the url, before it gets near gh. */
export function checkPrNumber(value: string | number): number {
	const text = String(value);
	if (!/^[1-9]\d{0,9}$/.test(text)) throw new Error(`Invalid pull request number: ${text}`);
	return Number(text);
}

/** Checks the pull request out in `cwd` as gh does: its branch, tracking the head's remote. */
export async function checkoutPullRequest(cwd: string, number: number): Promise<void> {
	await gh(cwd, ['pr', 'checkout', String(checkPrNumber(number))]);
}

// ponytail: the first 100 of each, no paging. A PR with more threads or comments loses the rest.
// Avatars at twice the size they're shown, for sharp screens
const QUERY = `query($owner: String!, $repo: String!, $number: Int!) {
  viewer { avatarUrl(size: 40) }
  repository(owner: $owner, name: $repo) {
    pullRequest(number: $number) {
      id number title body bodyHTML url state isDraft mergeable mergeStateStatus viewerDidAuthor
      viewerCanUpdate viewerCanUpdateBranch
      author { login avatarUrl(size: 40) }
      baseRefName headRefName baseRefOid headRefOid
      headRef { id }
      headRepositoryOwner { login }
      baseRepository {
        url sshUrl viewerPermission
        mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed deleteBranchOnMerge
      }
      reviewRequests(first: 20) {
        nodes {
          requestedReviewer {
            ... on User { login avatarUrl(size: 40) }
            ... on Team { name avatarUrl(size: 40) }
          }
        }
      }
      latestReviews(first: 20) { nodes { author { login avatarUrl(size: 40) } state } }
      commits(last: 1) {
        nodes {
          commit {
            statusCheckRollup {
              contexts(first: 100) {
                nodes {
                  ... on CheckRun {
                    name status conclusion detailsUrl startedAt completedAt
                    checkSuite { workflowRun { workflow { name } } }
                  }
                  ... on StatusContext { context state targetUrl }
                }
              }
            }
          }
        }
      }
      closingIssuesReferences(first: 10) { nodes { number title url } }
      comments(first: 100) { nodes { id author { login avatarUrl(size: 40) } body bodyHTML createdAt url viewerCanDelete viewerCanUpdate } }
      reviews(states: PENDING, first: 1) { nodes { id } }
      submitted: reviews(states: [APPROVED, CHANGES_REQUESTED, COMMENTED, DISMISSED], first: 100) {
        nodes { id author { login avatarUrl(size: 40) } state body bodyHTML submittedAt url }
      }
      reviewThreads(first: 100) {
        nodes {
          id path line startLine diffSide subjectType isResolved isOutdated viewerCanResolve viewerCanUnresolve
          comments(first: 100) {
            nodes { id author { login avatarUrl(size: 40) } body bodyHTML createdAt url state diffHunk pullRequestReview { id } viewerCanDelete viewerCanUpdate }
          }
        }
      }
    }
  }
}`;

interface RawComment {
	id: string;
	author: { login: string; avatarUrl: string } | null;
	body: string;
	bodyHTML: string;
	createdAt: string;
	url: string;
	state?: string;
	diffHunk?: string;
	/** the review a line comment was made in */
	pullRequestReview?: { id: string } | null;
	/** yours, or you're an admin; a review's own text isn't asked, GitHub can't delete it */
	viewerCanDelete?: boolean;
	viewerCanUpdate?: boolean;
}

export interface RawPullRequest {
	/** yours, from the query's `viewer` beside the pull request */
	viewerAvatar?: string;
	id: string;
	number: number;
	title: string;
	body: string;
	bodyHTML: string;
	url: string;
	state: PullRequest['state'];
	isDraft: boolean;
	mergeable: PullRequest['mergeable'];
	mergeStateStatus?: MergeState;
	viewerDidAuthor?: boolean;
	viewerCanUpdate?: boolean;
	viewerCanUpdateBranch?: boolean;
	/** the branch, null once it's deleted */
	headRef?: { id: string } | null;
	/** null once the fork is deleted */
	headRepositoryOwner?: { login: string } | null;
	author: { login: string; avatarUrl: string } | null;
	baseRefName: string;
	headRefName: string;
	baseRefOid: string;
	headRefOid: string;
	baseRepository: {
		url: string;
		sshUrl: string;
		viewerPermission?: string | null;
		mergeCommitAllowed?: boolean;
		squashMergeAllowed?: boolean;
		rebaseMergeAllowed?: boolean;
		deleteBranchOnMerge?: boolean;
	};
	// a team has a name instead of a login, a reviewer that's gone neither
	reviewRequests: {
		nodes: { requestedReviewer: { login?: string; name?: string; avatarUrl: string } | null }[];
	};
	latestReviews: {
		nodes: { author: { login: string; avatarUrl: string } | null; state: ReviewState }[];
	};
	commits: {
		nodes: {
			commit: {
				statusCheckRollup: {
					contexts: { nodes: RawCheck[] };
				} | null;
			};
		}[];
	};
	closingIssuesReferences: { nodes: PullRequest['issues'] };
	comments: { nodes: RawComment[] };
	reviews: { nodes: { id: string }[] };
	submitted: {
		nodes: (Omit<RawComment, 'createdAt' | 'diffHunk'> & {
			state: ReviewState;
			submittedAt: string;
		})[];
	};
	reviewThreads: {
		nodes: {
			id: string;
			path: string;
			line: number | null;
			startLine: number | null;
			diffSide: 'LEFT' | 'RIGHT';
			subjectType: 'LINE' | 'FILE';
			isResolved: boolean;
			isOutdated: boolean;
			viewerCanResolve?: boolean;
			viewerCanUnresolve?: boolean;
			comments: { nodes: RawComment[] };
		}[];
	};
}

/** What GitHub's GraphQL answers, as a PullRequest. */
export function toPullRequest(raw: RawPullRequest): PullRequest {
	// a thread's file names the language of its ```suggestions
	const comment = (c: RawComment, kind?: PrComment['deletable'], path?: string): PrComment => ({
		id: c.id,
		// a deleted account has no author
		author: c.author?.login ?? 'ghost',
		avatar: c.author?.avatarUrl ?? '',
		body: c.body,
		html: githubMarkdown(c.body, c.bodyHTML, path),
		createdAt: c.createdAt,
		url: c.url,
		pending: c.state === 'PENDING',
		...(kind && c.viewerCanDelete && { deletable: kind }),
		...(kind && c.viewerCanUpdate && { editable: kind })
	});
	const threads = raw.reviewThreads.nodes.map((t): ReviewThread => ({
		id: t.id,
		path: t.path,
		file: t.subjectType === 'FILE',
		line: t.line,
		startLine: t.startLine,
		side: t.diffSide === 'LEFT' ? 'old' : 'new',
		isResolved: t.isResolved,
		isOutdated: t.isOutdated,
		canResolve: !!(t.isResolved ? t.viewerCanUnresolve : t.viewerCanResolve),
		diffHunk: t.comments.nodes[0]?.diffHunk ?? '',
		comments: t.comments.nodes.map((c) => comment(c, 'thread', t.path))
	}));
	// a thread belongs to the review that started it, replies and all: answering with
	// "Add single comment" makes a review of each reply, it says nothing on its own
	const started = new Map<string, string[]>();
	for (const t of raw.reviewThreads.nodes) {
		const review = t.comments.nodes[0]?.pullRequestReview?.id;
		if (review) started.set(review, [...(started.get(review) ?? []), t.id]);
	}
	const reviews = raw.submitted.nodes
		.filter(
			(r) =>
				r.body.trim() ||
				r.state === 'APPROVED' ||
				r.state === 'CHANGES_REQUESTED' ||
				started.has(r.id)
		)
		.map((r) => ({
			...comment({ ...r, createdAt: r.submittedAt }),
			review: r.state,
			threads: started.get(r.id) ?? []
		}));
	// newest activity last: a fresh reply brings its review along, among the latest
	const activity = (c: PrComment) =>
		(c.threads ?? []).reduce((at, id) => {
			const last = threads.find((t) => t.id === id)?.comments.at(-1)?.createdAt ?? '';
			return last > at ? last : at;
		}, c.createdAt);
	return {
		id: raw.id,
		number: raw.number,
		title: raw.title,
		body: raw.body,
		bodyHtml: githubMarkdown(raw.body, raw.bodyHTML),
		url: raw.url,
		author: raw.author?.login ?? 'ghost',
		avatar: raw.author?.avatarUrl ?? '',
		state: raw.state,
		isDraft: raw.isDraft,
		mergeable: raw.mergeable,
		// filled in once the base is here to count against
		behind: null,
		reviewers: toReviewers(raw),
		checks: toChecks(raw.commits.nodes[0]?.commit.statusCheckRollup?.contexts.nodes ?? null),
		issues: raw.closingIssuesReferences.nodes,
		baseRefName: raw.baseRefName,
		headRefName: raw.headRefName,
		baseRefOid: raw.baseRefOid,
		headRefOid: raw.headRefOid,
		comments: [...raw.comments.nodes.map((c) => comment(c, 'issue')), ...reviews].sort((a, b) =>
			activity(a).localeCompare(activity(b))
		),
		threads,
		pendingReviewId: raw.reviews.nodes[0]?.id ?? null,
		mine: raw.viewerDidAuthor === true,
		mergeState: raw.mergeStateStatus ?? 'UNKNOWN',
		canEdit: raw.viewerCanUpdate === true,
		canMerge: ['ADMIN', 'MAINTAIN', 'WRITE'].includes(raw.baseRepository.viewerPermission ?? ''),
		canUpdateBranch: raw.viewerCanUpdateBranch === true,
		// the way most repos settle on first
		mergeMethods: (
			[
				['SQUASH', raw.baseRepository.squashMergeAllowed],
				['MERGE', raw.baseRepository.mergeCommitAllowed],
				['REBASE', raw.baseRepository.rebaseMergeAllowed]
			] as const
		).flatMap(([method, allowed]) => (allowed ? [method] : [])),
		// GitHub deletes it itself where the repo says so
		headOwner: raw.headRepositoryOwner?.login ?? '',
		branchToDelete: raw.baseRepository.deleteBranchOnMerge ? null : (raw.headRef?.id ?? null),
		viewerAvatar: raw.viewerAvatar ?? ''
	};
}

/** Who reviewed, with their latest verdict, and who's asked to and hasn't since. */
function toReviewers(raw: RawPullRequest): Reviewer[] {
	const requested = raw.reviewRequests.nodes.flatMap(({ requestedReviewer: r }) =>
		r ? [{ name: r.login ?? r.name ?? '', avatar: r.avatarUrl, state: 'REQUESTED' as const }] : []
	);
	const reviewed = raw.latestReviews.nodes
		// asked again, they owe a new review
		.filter((r) => r.author && !requested.some((q) => q.name === r.author?.login))
		.map((r) => ({
			name: r.author?.login ?? '',
			avatar: r.author?.avatarUrl ?? '',
			state: r.state
		}));
	return [...reviewed, ...requested];
}

/** A check run or a commit status, whichever fields its kind has. */
type RawCheck = {
	name?: string;
	status?: string;
	conclusion?: string | null;
	detailsUrl?: string | null;
	startedAt?: string | null;
	completedAt?: string | null;
	checkSuite?: { workflowRun: { workflow: { name: string } } | null } | null;
	context?: string;
	state?: string;
	targetUrl?: string | null;
};

const ORDER: CheckOutcome[] = ['failing', 'running', 'passed', 'skipped'];

/** The head commit's checks, counted by outcome and listed failing first, null where it has none. */
export function toChecks(contexts: RawCheck[] | null): Checks | null {
	if (!contexts?.length) return null;
	const checks: Checks = { failing: 0, running: 0, passed: 0, skipped: 0, runs: [] };
	for (const c of contexts) {
		// a check run says how it ended once it's done, a commit status has a state
		const state = c.state ?? (c.status === 'COMPLETED' ? c.conclusion : 'PENDING');
		const outcome: CheckOutcome =
			state === 'SUCCESS'
				? 'passed'
				: state === 'SKIPPED' || state === 'NEUTRAL'
					? 'skipped'
					: state === 'PENDING' || state === 'EXPECTED'
						? 'running'
						: 'failing';
		checks[outcome]++;
		checks.runs.push({
			name: c.name ?? c.context ?? '',
			workflow: c.checkSuite?.workflowRun?.workflow.name ?? '',
			outcome,
			url: c.detailsUrl ?? c.targetUrl ?? '',
			seconds:
				c.startedAt && c.completedAt
					? (Date.parse(c.completedAt) - Date.parse(c.startedAt)) / 1000
					: null
		});
	}
	checks.runs.sort((a, b) => ORDER.indexOf(a.outcome) - ORDER.indexOf(b.outcome));
	return checks;
}

async function fetchRaw(root: string, number: number): Promise<RawPullRequest> {
	const out = await gh(root, [
		'api',
		'graphql',
		// gh fills these in from the repo's remotes
		'-F',
		'owner={owner}',
		'-F',
		'repo={repo}',
		'-F',
		`number=${number}`,
		'-f',
		`query=${QUERY}`
	]);
	const { data } = JSON.parse(out);
	const pr = data?.repository?.pullRequest;
	if (!pr) throw new Error(`No pull request #${number}`);
	return { ...pr, viewerAvatar: data.viewer?.avatarUrl };
}

/** A pull request as GitHub has it now, without fetching its commits. */
export async function loadPullRequest(root: string, number: number): Promise<PullRequest> {
	return toPullRequest(await fetchRaw(root, checkPrNumber(number)));
}

/**
 * A pull request and the range its diff is: from where its head split off its base
 * to its head. Fetches the commits first when they aren't here, fork PRs included.
 */
export async function readPullRequest(
	root: string,
	number: number
): Promise<{ pr: PullRequest; from: string; to: string }> {
	const raw = await fetchRaw(root, checkPrNumber(number));
	const pr = toPullRequest(raw);
	const have = (sha: string) => resolveCommit(root, sha).then(Boolean, () => false);
	const [haveHead, haveBase] = await Promise.all([have(pr.headRefOid), have(pr.baseRefOid)]);
	if (!haveHead || !haveBase) {
		const ssh = (await gh(root, ['config', 'get', 'git_protocol']).catch(() => '')).trim();
		const url = ssh === 'ssh' ? raw.baseRepository.sshUrl : raw.baseRepository.url;
		// into FETCH_HEAD only, no refs of the repo change
		if (!haveHead) await gitFetch(root, ['--quiet', url, `refs/pull/${number}/head`]);
		// the base by its commit, its branch may have been deleted since. GitHub still hands
		// out a commit it has, so only a base that's gone from it fails
		if (!haveBase) await gitFetch(root, ['--quiet', url, pr.baseRefOid]).catch(() => {});
	}
	if (!(await have(pr.baseRefOid))) {
		throw new Error(`The base of #${number}, ${pr.baseRefName}, can't be fetched from GitHub`);
	}
	const [from, to] = await Promise.all([
		mergeBase(root, pr.baseRefOid, pr.headRefOid),
		resolveCommit(root, pr.headRefOid)
	]);
	if (!from) throw new Error(`#${number} shares no history with ${pr.baseRefName}`);
	// the commits on the base since the PR split off it
	pr.behind = Number(await git(root, ['rev-list', '--count', `${from}..${pr.baseRefOid}`]));
	return { pr, from, to };
}

/**
 * The open pull requests as read last, served while GitHub is asked again, see
 * revalidatePr. The reads asked at about the same time share one, `force` asks anyway.
 */
export function recentPullRequests(root: string, force = false) {
	const key = prsKey(root);
	return revalidatePr(
		key,
		() => recentRead(`${key}\0read`, () => listPullRequests(root), force),
		force
	);
}

/** Open pull requests, null when gh isn't installed or signed in, or the repo isn't on GitHub. */
export async function listPullRequests(root: string): Promise<PrSummary[] | null> {
	const fields =
		'number,title,author,headRefName,baseRefName,isDraft,updatedAt,reviewDecision,reviewRequests,latestReviews';
	try {
		const [out, me] = await Promise.all([
			gh(root, ['pr', 'list', '--limit', '100', '--json', fields]),
			viewer(root)
		]);
		return (JSON.parse(out) as RawSummary[]).map((p) => toPrSummary(p, me));
	} catch {
		return null;
	}
}

export interface RawSummary extends Omit<
	PrSummary,
	'author' | 'mine' | 'requested' | 'reviewed' | 'reviewDecision'
> {
	author: { login: string } | null;
	reviewDecision: string;
	/** a team's has a slug instead of a login */
	reviewRequests: { login?: string }[];
	latestReviews: { author: { login: string } | null; state: string }[];
}

/** A listed pull request, with where you stand on it worked out for `me`. */
export function toPrSummary(raw: RawSummary, me: string): PrSummary {
	const { reviewRequests, latestReviews, ...rest } = raw;
	const review = latestReviews.find((r) => r.author?.login === me)?.state;
	const author = raw.author?.login ?? 'ghost';
	return {
		...rest,
		author,
		reviewDecision: (raw.reviewDecision || null) as PrSummary['reviewDecision'],
		mine: author === me,
		// ponytail: only requests to you by name, team membership isn't in this data.
		// A second `gh pr list --search review-requested:@me` would add your teams'
		requested: reviewRequests.some((r) => r.login === me),
		reviewed:
			review === 'APPROVED' || review === 'CHANGES_REQUESTED' || review === 'COMMENTED'
				? review
				: null
	};
}

/** The signed-in login, asked once: it doesn't change while the server runs. */
let login: Promise<string> | undefined;
function viewer(root: string): Promise<string> {
	login ??= gh(root, ['api', 'user', '--jq', '.login']).then(
		(out) => out.trim(),
		(error) => {
			// not signed in yet, ask again next time
			login = undefined;
			throw error;
		}
	);
	return login;
}

// ---------------------------------------------------------------------------
// review comments: posted at once, or added to your pending review, finished and submitted on GitHub

/** A GraphQL request with its variables as the request body, nothing in them needs escaping. */
async function graphql(root: string, query: string, variables: Record<string, unknown>) {
	const out = await gh(
		root,
		['api', 'graphql', '--input', '-'],
		JSON.stringify({ query, variables })
	);
	const { data, errors } = JSON.parse(out);
	if (errors?.length) throw new Error(errors.map((e: { message: string }) => e.message).join(', '));
	return data;
}

// ponytail: a pending review's first 100 comments are checked for one already there
const PENDING = `query($pr: ID!) {
  node(id: $pr) {
    ... on PullRequest {
      headRefOid
      reviews(states: PENDING, first: 1) {
        nodes { id comments(first: 100) { nodes { path body } } }
      }
    }
  }
}`;
const START = `mutation($pr: ID!, $commit: GitObjectID) {
  addPullRequestReview(input: { pullRequestId: $pr, commitOID: $commit }) { pullRequestReview { id } }
}`;
const SUBMIT = `mutation($review: ID!) {
  submitPullRequestReview(input: { pullRequestReviewId: $review, event: COMMENT }) { clientMutationId }
}`;
const THREAD = `mutation($input: AddPullRequestReviewThreadInput!) {
  addPullRequestReviewThread(input: $input) { thread { id } }
}`;
const REPLY = `mutation($input: AddPullRequestReviewThreadReplyInput!) {
  addPullRequestReviewThreadReply(input: $input) { comment { id } }
}`;

const NODE_ID = /^[A-Za-z0-9_-]{1,100}$/;
// the page names commits by short shas, GitHub takes full ones
const SHA = /^[0-9a-f]{7,40}$/;
// GitHub's own limit on a comment
const MAX_BODY = 65_536;
const LINE = (n: unknown) => n === undefined || (Number.isInteger(n) && (n as number) > 0);

/** Checks a suggestion from the page before it goes anywhere near GitHub. */
export function checkSuggestion(s: Suggestion): Suggestion {
	const valid =
		typeof s?.body === 'string' &&
		s.body.trim() !== '' &&
		s.body.length <= MAX_BODY &&
		(s.kind === 'reply'
			? typeof s.thread === 'string' && NODE_ID.test(s.thread)
			: s.kind === 'review' &&
				typeof s.path === 'string' &&
				s.path !== '' &&
				(s.side === 'old' || s.side === 'new') &&
				LINE(s.line) &&
				LINE(s.startLine) &&
				(s.startLine === undefined || (s.line !== undefined && s.startLine <= s.line)));
	if (!valid) throw new Error('That comment is not one GitHub can take');
	return s;
}

/** The input for a new thread in the review: on lines, or on the whole file without them. */
export function threadInput(review: string, s: Extract<Suggestion, { kind: 'review' }>) {
	const side = s.side === 'old' ? 'LEFT' : 'RIGHT';
	if (s.line === undefined) {
		return { pullRequestReviewId: review, path: s.path, body: s.body, subjectType: 'FILE' };
	}
	return {
		pullRequestReviewId: review,
		path: s.path,
		body: s.body,
		subjectType: 'LINE',
		line: s.line,
		side,
		// one line is no range
		...(s.startLine !== undefined &&
			s.startLine < s.line && { startLine: s.startLine, startSide: side })
	};
}

/** Your pending review on a pull request, as GitHub has it. */
export interface PendingReview {
	id: string;
	comments: { path: string; body: string }[];
}

/**
 * What adding a comment takes: starting a review, adding it to the pending one, or
 * nothing when it's in there already, so a second click or a card offered again after a
 * reload doesn't post it twice. GitHub numbers a new thread's lines on the pull request's
 * head `head`, whichever commit the review was started at, so lines numbered on the
 * `commit` the page shows are turned down once that's no longer the head. A reply has no lines.
 * Posting at once is a review of its own, submitted at once, so not beside a pending one:
 * GitHub only has Add review comment then.
 */
export function draftStep(
	pending: PendingReview | null,
	head: string,
	commit: string,
	s: Suggestion,
	post = false
): 'start' | 'add' | 'skip' {
	if (s.kind === 'review' && !sameSha(head, commit)) {
		throw new Error(
			`The pull request has new commits since this page loaded (now at ${head.slice(0, 7)}), reload to comment on them`
		);
	}
	if (post && pending) {
		throw new Error('You have a review in progress, add this to it or finish it on GitHub first');
	}
	if (!pending) return 'start';
	const body = s.body.trim();
	const there = pending.comments.some(
		(c) => c.body.trim() === body && (s.kind === 'reply' || c.path === s.path)
	);
	return there ? 'skip' : 'add';
}

// one at a time per pull request: two at once would each find no pending review and both
// start one, GitHub turns the second down
const drafting = new Map<string, Promise<unknown>>();

/**
 * Comments on the pull request: with `post` at once, otherwise in your pending review,
 * starting one at `commit` (the head the diff shows) when there's none, which only you see
 * until you finish it on GitHub. Returns whether it was added or was there already.
 */
export function addReviewComment(
	root: string,
	pr: string,
	commit: string,
	suggestion: Suggestion,
	post = false
): Promise<'added' | 'already'> {
	if (!NODE_ID.test(pr)) throw new Error('Invalid pull request');
	if (!SHA.test(commit)) throw new Error(`Invalid commit: ${commit}`);
	const s = checkSuggestion(suggestion);
	const next = (drafting.get(pr) ?? Promise.resolve()).then(() => draft(root, pr, commit, s, post));
	drafting.set(
		pr,
		next.catch(() => {})
	);
	return next;
}

async function draft(root: string, pr: string, commit: string, s: Suggestion, post: boolean) {
	// asked every time, a review finished on GitHub since the page loaded is gone
	const node = (await graphql(root, PENDING, { pr })).node;
	const found = node?.reviews?.nodes[0];
	const pending: PendingReview | null = found
		? { id: found.id, comments: found.comments.nodes }
		: null;
	const step = draftStep(pending, node?.headRefOid ?? '', commit, s, post);
	if (step === 'skip') return 'already';
	const review: string =
		pending?.id ??
		(
			await graphql(root, START, {
				pr,
				commit: (await git(root, ['rev-parse', '--verify', `${commit}^{commit}`])).trim()
			})
		).addPullRequestReview.pullRequestReview.id;
	if (s.kind === 'reply') {
		await graphql(root, REPLY, {
			input: { pullRequestReviewId: review, pullRequestReviewThreadId: s.thread, body: s.body }
		});
	} else {
		await graphql(root, THREAD, { input: threadInput(review, s) });
	}
	if (post) await graphql(root, SUBMIT, { review });
	return 'added';
}

// ---------------------------------------------------------------------------
// deleting or editing a comment, one GitHub says you may: on the conversation, or in a review thread

const DELETE = {
	issue: `mutation($id: ID!) { deleteIssueComment(input: { id: $id }) { clientMutationId } }`,
	thread: `mutation($id: ID!) { deletePullRequestReviewComment(input: { id: $id }) { clientMutationId } }`
};

const UPDATE = {
	issue: `mutation($id: ID!, $body: String!) { updateIssueComment(input: { id: $id, body: $body }) { clientMutationId } }`,
	thread: `mutation($id: ID!, $body: String!) { updatePullRequestReviewComment(input: { pullRequestReviewCommentId: $id, body: $body }) { clientMutationId } }`
};

const COMMENT = `mutation($pr: ID!, $body: String!) {
  addComment(input: { subjectId: $pr, body: $body }) { clientMutationId }
}`;

/** Comments on the pull request `pr` (its node id), posted at once, not part of a review. */
export async function addPrComment(root: string, pr: string, body: string) {
	if (!NODE_ID.test(pr)) throw new Error('Invalid pull request');
	await graphql(root, COMMENT, { pr, body: checkBody(body) });
}

function checkBody(body: string) {
	if (typeof body !== 'string' || !body.trim() || body.length > MAX_BODY) {
		throw new Error('That comment is not one GitHub can take');
	}
	return body;
}

export async function editComment(
	root: string,
	id: string,
	kind: 'issue' | 'thread',
	body: string
) {
	if (!NODE_ID.test(id)) throw new Error('Invalid comment');
	if (kind !== 'issue' && kind !== 'thread') throw new Error('Invalid comment');
	await graphql(root, UPDATE[kind], { id, body: checkBody(body) });
}

export async function deleteComment(root: string, id: string, kind: 'issue' | 'thread') {
	if (!NODE_ID.test(id)) throw new Error('Invalid comment');
	if (kind !== 'issue' && kind !== 'thread') throw new Error('Invalid comment');
	await graphql(root, DELETE[kind], { id });
}

// ---------------------------------------------------------------------------
// resolving a review thread, and finishing your review with a verdict

const RESOLVE = {
	resolve: `mutation($id: ID!) { resolveReviewThread(input: { threadId: $id }) { clientMutationId } }`,
	unresolve: `mutation($id: ID!) { unresolveReviewThread(input: { threadId: $id }) { clientMutationId } }`
};

/** Resolves a review thread, or opens it again. */
export async function resolveThread(root: string, id: string, resolved: boolean) {
	if (!NODE_ID.test(id)) throw new Error('Invalid thread');
	await graphql(root, RESOLVE[resolved ? 'resolve' : 'unresolve'], { id });
}

export const VERDICT_EVENTS = ['COMMENT', 'APPROVE', 'REQUEST_CHANGES'] as const;
export type VerdictEvent = (typeof VERDICT_EVENTS)[number];

const SUBMIT_PENDING = `mutation($review: ID!, $event: PullRequestReviewEvent!, $body: String) {
  submitPullRequestReview(input: { pullRequestReviewId: $review, event: $event, body: $body }) { clientMutationId }
}`;
const REVIEW = `mutation($pr: ID!, $event: PullRequestReviewEvent!, $body: String) {
  addPullRequestReview(input: { pullRequestId: $pr, event: $event, body: $body }) { clientMutationId }
}`;

/**
 * Submits your review with a verdict and an optional summary: the pending one with its
 * comments, asked for anew in case it was finished on GitHub since, or a new one of its own.
 */
export async function submitReview(root: string, pr: string, event: VerdictEvent, body: string) {
	if (!NODE_ID.test(pr)) throw new Error('Invalid pull request');
	if (!VERDICT_EVENTS.includes(event)) throw new Error('Invalid review');
	if (typeof body !== 'string' || body.length > MAX_BODY)
		throw new Error('That review is too long');
	const review: string | undefined = (await graphql(root, PENDING, { pr })).node?.reviews?.nodes[0]
		?.id;
	const text = body.trim() || undefined;
	if (review) await graphql(root, SUBMIT_PENDING, { review, event, body: text });
	else await graphql(root, REVIEW, { pr, event, body: text });
}

// ---------------------------------------------------------------------------
// what happens to the pull request itself: closed, opened again, drafted, brought up to date, merged

const CHANGE = {
	close: `mutation($pr: ID!) { closePullRequest(input: { pullRequestId: $pr }) { clientMutationId } }`,
	reopen: `mutation($pr: ID!) { reopenPullRequest(input: { pullRequestId: $pr }) { clientMutationId } }`,
	ready: `mutation($pr: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $pr }) { clientMutationId } }`,
	draft: `mutation($pr: ID!) { convertPullRequestToDraft(input: { pullRequestId: $pr }) { clientMutationId } }`
};
export type PrChange = keyof typeof CHANGE;

export async function changePullRequest(root: string, pr: string, change: PrChange) {
	if (!NODE_ID.test(pr)) throw new Error('Invalid pull request');
	if (!Object.hasOwn(CHANGE, change)) throw new Error('Invalid change');
	await graphql(root, CHANGE[change], { pr });
}

const FULL_SHA = /^[0-9a-f]{40}$/;

// ponytail: merges the base in, GitHub's rebase update isn't offered
const UPDATE_BRANCH = `mutation($pr: ID!, $head: GitObjectID!) {
  updatePullRequestBranch(input: { pullRequestId: $pr, expectedHeadOid: $head }) { clientMutationId }
}`;

/** Merges the base into the pull request's branch, as long as its head is still `head`. */
export async function updateBranch(root: string, pr: string, head: string) {
	if (!NODE_ID.test(pr)) throw new Error('Invalid pull request');
	if (!FULL_SHA.test(head)) throw new Error(`Invalid commit: ${head}`);
	await graphql(root, UPDATE_BRANCH, { pr, head });
}

const MERGE = `mutation($pr: ID!, $method: PullRequestMergeMethod!, $head: GitObjectID!, $headline: String, $body: String) {
  mergePullRequest(input: { pullRequestId: $pr, mergeMethod: $method, expectedHeadOid: $head, commitHeadline: $headline, commitBody: $body }) { clientMutationId }
}`;
const DELETE_REF = `mutation($ref: ID!) { deleteRef(input: { refId: $ref }) { clientMutationId } }`;

export interface MergeOptions {
	method: MergeMethod;
	/** the head the page showed: GitHub turns the merge down if there's more since */
	head: string;
	/** the commit's message, GitHub's own where left empty */
	headline?: string;
	body?: string;
	/** the branch's ref id, deleted once it's merged */
	deleteBranch?: string;
}

/** Merges the pull request, then deletes its branch when asked. */
export async function mergePullRequest(root: string, pr: string, o: MergeOptions) {
	if (!NODE_ID.test(pr)) throw new Error('Invalid pull request');
	if (!['MERGE', 'SQUASH', 'REBASE'].includes(o.method)) throw new Error('Invalid merge method');
	if (!FULL_SHA.test(o.head)) throw new Error(`Invalid commit: ${o.head}`);
	if (o.deleteBranch !== undefined && !NODE_ID.test(o.deleteBranch))
		throw new Error('Invalid branch');
	const text = (s: unknown) => {
		if (s !== undefined && (typeof s !== 'string' || s.length > MAX_BODY)) {
			throw new Error('That commit message is too long');
		}
		return (s as string | undefined)?.trim() || undefined;
	};
	await graphql(root, MERGE, {
		pr,
		method: o.method,
		head: o.head,
		headline: text(o.headline),
		body: text(o.body)
	});
	if (!o.deleteBranch) return;
	try {
		await graphql(root, DELETE_REF, { ref: o.deleteBranch });
	} catch (e) {
		throw new Error(`Merged, but the branch wasn't deleted: ${(e as Error).message}`);
	}
}
