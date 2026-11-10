<script lang="ts">
	import Button from '$lib/components/Button.svelte';
	import { tick, untrack, type ComponentProps } from 'svelte';
	import type { Live, Threads } from '$lib/chats/threads.svelte';
	import type { DiffFile } from '$lib/diff/types';
	import type { Anchor } from '$lib/diff/span';
	import type { Message, ShownSuggestion, Thread } from '$lib/chats/types';
	import { errorText } from '$lib/errors';
	import { createMarkdown } from '$lib/markdown';
	import AddedLines from './AddedLines.svelte';
	import { extensionOf } from '$lib/chat/editor';
	import ChatField from '../chat/ChatField.svelte';
	import StreamText from '../chat/StreamText.svelte';
	import Refs from '../chat/Refs.svelte';
	import PastedImages from '../chat/PastedImages.svelte';
	import { chatImage } from '$lib/chats/chats.remote';
	import Trail from './Trail.svelte';
	import Composer from '../chat/Composer.svelte';
	import ChatHeader from '../chat/ChatHeader.svelte';
	import AgentPickers from '../agents/AgentPickers.svelte';
	import TurnMeta from '../chat/TurnMeta.svelte';
	import UserMessage from '../chat/UserMessage.svelte';
	import Working, { workedFor } from '../chat/Working.svelte';

	interface Props {
		threads: Threads;
		thread: Thread;
		/** the section or file the lines are in */
		title: string;
		/** a second, quieter line under the title */
		detail?: string;
		/** the title shows the lines in the diff when clicked */
		onreveal?: () => void;
		/** a suggested comment's Jump shows its lines, or its file, in the diff */
		onjump?: (anchor: Anchor) => void;
		/** the header's back to the list, open bigger and close, see ChatHeader */
		onback?: () => void;
		expand?: ComponentProps<typeof ChatHeader>['expand'];
		onclose?: () => void;
		/** the diff, for the lines an answer points at */
		files?: DiffFile[];
	}

	let { threads, thread, title, detail, onreveal, onjump, onback, expand, onclose, files }: Props =
		$props();

	const markdown = createMarkdown();
	const live = $derived(threads.live[thread.id]);
	const lost = $derived(threads.lost[thread.id] ?? false);
	const cost = $derived(thread.messages.reduce((sum, m) => sum + (m.cost ?? 0), 0));
	/** where Delete sits: beside Copy, or Retry, under the first answer */
	const firstAnswer = $derived(thread.messages.findIndex((m) => m.role === 'assistant'));

	let sending = $state(false);
	let failure = $state('');
	let confirming = $state(false);

	let now = $state(Date.now());
	$effect(() => {
		if (!live) return;
		const timer = setInterval(() => (now = Date.now()), 500);
		return () => clearInterval(timer);
	});
	/** what it's on, after "Working for 12s" */
	const activity = $derived.by(() => {
		if (!live) return '';
		if (live.text) return 'Writing';
		const last = live.steps.at(-1);
		if (last?.type === 'tool') return last.text;
		if (last?.type === 'thinking') return 'Thinking';
		return live.status;
	});

	async function send(text: string) {
		sending = true;
		failure = '';
		try {
			await threads.ask(text, thread.id);
		} catch (e) {
			failure = errorText(e);
		} finally {
			sending = false;
		}
	}

	async function paste(id: string, files: File[]) {
		failure = '';
		try {
			await threads.addImages(id, files);
		} catch (e) {
			failure = errorText(e);
		}
	}

	async function retry() {
		failure = '';
		try {
			await threads.retry(thread.id);
		} catch (e) {
			failure = errorText(e);
		}
	}

	async function remove() {
		try {
			await threads.remove(thread.id);
		} catch (e) {
			failure = errorText(e);
		}
	}

	const seconds = (ms?: number) => `${Math.max(1, Math.round((ms ?? 0) / 1000))}s`;
	const money = (usd: number) => (usd < 0.001 ? '<$0.001' : `$${usd.toFixed(usd < 0.1 ? 3 : 2)}`);

	const tokens = (n: number) => (n < 1000 ? `${n}` : `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`);

	const meta = (message: Message) => [
		message.model?.replace(/\[.*\]$/, ''),
		message.durationMs !== undefined && seconds(message.durationMs),
		message.cost !== undefined && money(message.cost)
	];

	/** what was just copied: one of an answer's suggestions as `i.n` */
	let copied = $state<string | null>(null);
	async function copy(text: string, key: string) {
		await navigator.clipboard.writeText(text).catch(() => {});
		copied = key;
		setTimeout(() => (copied = null), 1200);
	}

	/** suggestions on their way to GitHub, posted, in your pending review, or turned down, by key */
	let drafted = $state<Record<string, 'sending' | 'posted' | 'added' | { error: string }>>({});
	async function draft(
		{ html: _, span: __, ...suggestion }: ShownSuggestion,
		key: string,
		post: boolean
	) {
		if (typeof drafted[key] === 'string') return;
		drafted[key] = 'sending';
		try {
			await threads.comment(suggestion, post);
			drafted[key] = post ? 'posted' : 'added';
		} catch (e) {
			drafted[key] = { error: errorText(e) };
		}
	}

	/** Where a suggested comment goes, labelled like a thread's lines. */
	function where(suggestion: ShownSuggestion): string {
		if (suggestion.kind === 'reply') return 'reply to a review thread';
		if (suggestion.line === undefined) return 'whole file';
		const { line, startLine } = suggestion;
		const lines = startLine ? `lines ${startLine}–${line}` : `line ${line}`;
		return suggestion.side === 'old' ? `${lines}, old side` : lines;
	}

	/** A suggestion to paste into an agent: where it's about, as `path:12-14`, above it. */
	function copyText(suggestion: ShownSuggestion): string {
		if (suggestion.kind === 'reply') return suggestion.body;
		const { path, line, startLine, side } = suggestion;
		const at = line === undefined ? '' : `:${startLine ? `${startLine}-` : ''}${line}`;
		return `${path}${at}${side === 'old' ? ' (old side)' : ''}\n\n${suggestion.body}`;
	}

	/** The answer being written, in the place its message will take, so it stays the same element. */
	type Item = Message & { live?: Live };
	const items = $derived<Item[]>(
		live && thread.messages.at(-1)?.role === 'user'
			? [...thread.messages, { role: 'assistant', text: live.text, createdAt: '', live }]
			: thread.messages
	);
	/** questions and the answers to them, by the index of their first message */
	const turns = $derived.by(() => {
		const out: { start: number; items: Item[] }[] = [];
		items.forEach((item, i) => {
			if (item.role === 'user' || !out.length) out.push({ start: i, items: [] });
			out.at(-1)!.items.push(item);
		});
		return out;
	});

	// A question sent here goes to the top, its answer growing under it while the view
	// stays still, its turn tall enough for that. The view follows the answer only once it
	// outgrows the view and the reader is at the bottom, scrolling up stops that until they're
	// back. It starts at the bottom, the lens makes a new one of these for each question
	let body = $state<HTMLElement>();
	let viewport = $state(0);
	/** the body's padding, above and below */
	let pad = $state({ top: 0, bottom: 0 });
	let following = true;
	/** the question sent last while this was open */
	let sent = $state<number | null>(null);
	let count = untrack(() => thread.messages.length);
	$effect(() => {
		const n = thread.messages.length;
		if (n > count && thread.messages[n - 1].role === 'user') {
			sent = n - 1;
			tick().then(() => {
				const turn = body?.querySelector(`[data-turn="${n - 1}"]`);
				if (!body || !turn) return;
				const top =
					turn.getBoundingClientRect().top - body.getBoundingClientRect().top + body.scrollTop;
				const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
				body.scrollTo({ top: top - pad.top, behavior: reduced ? 'instant' : 'smooth' });
			});
		}
		count = n;
	});
</script>

{#snippet deleting()}
	{#if confirming}
		<button
			type="button"
			class="rounded-full bg-del/10 px-2 font-medium text-del hover:bg-del/15"
			onclick={remove}
			onblur={() => (confirming = false)}
			{@attach (el) => el.focus()}>Delete question</button
		>
	{:else}
		<button type="button" class="hover:text-del" onclick={() => (confirming = true)}>Delete</button>
	{/if}
{/snippet}

<section class="flex min-h-0 min-w-0 flex-col">
	<ChatHeader
		{title}
		{detail}
		{onreveal}
		revealTitle="Show these lines in the diff"
		{onback}
		{expand}
		{onclose}
	/>

	<div
		bind:this={body}
		bind:clientHeight={viewport}
		class="min-h-0 flex-1 overflow-y-auto px-3 pt-4 pb-6"
		onscroll={(e) => {
			const el = e.currentTarget;
			following = el.scrollHeight - el.scrollTop - el.clientHeight < 8;
		}}
		{@attach (el) => {
			const style = getComputedStyle(el);
			pad = { top: parseFloat(style.paddingTop), bottom: parseFloat(style.paddingBottom) };
		}}
	>
		<!-- as wide as a session's column -->
		<div
			class="mx-auto max-w-[48rem]"
			{@attach (el) => {
				const observer = new ResizeObserver(() => {
					if (following && body) body.scrollTop = body.scrollHeight;
				});
				observer.observe(el);
				return () => observer.disconnect();
			}}
		>
			{#each turns as turn, t (turn.start)}
				<div
					data-turn={turn.start}
					style:min-height={t === turns.length - 1 && sent === turn.start
						? `${viewport - pad.top - pad.bottom}px`
						: undefined}
				>
					{#each turn.items as message, j (j)}
						{@const i = turn.start + j}
						{@const last = i === thread.messages.length - 1}
						{#if message.role === 'user'}
							<Refs {files} source={threads.source} {onjump}>
								<UserMessage
									html={message.text ? markdown.render(message.text) : undefined}
									context={message.context}
									images={(message.images ?? []).flatMap(
										(name) => chatImage({ repo: threads.source.repo, name }).current ?? []
									)}
									{onjump}
									first={i === 0}
									at={threads.asked?.thread === thread.id && threads.asked.message === i
										? threads.asked.at
										: undefined}
								/>
							</Refs>
						{:else}
							<div class="mt-3.5">
								<Trail
									steps={message.live?.steps ?? message.steps ?? []}
									live={message.live}
									thinkingMs={message.thinkingMs}
									thinkingTokens={message.thinkingTokens}
									preferOpen={threads.trailOpen}
								/>
								{#if message.error}
									<!-- a stopped or failed turn's line, a session's too -->
									{@const stopped = message.error === 'Cancelled'}
									<TurnMeta
										parts={[stopped && `Stopped after ${seconds(message.durationMs)}`]}
										error={stopped ? undefined : `Couldn't answer: ${message.error}`}
									>
										{#if last && !live}
											<button type="button" class="hover:text-fg" onclick={retry}
												>{stopped ? 'Ask again' : 'Retry'}</button
											>
										{/if}
										{#if i === firstAnswer}{@render deleting()}{/if}
									</TurnMeta>
								{:else}
									<!-- the answer being written stays this element when its message comes in -->
									<Refs {files} source={threads.source} saved={message.refs} {onjump}>
										<StreamText text={message.text} streaming={!!message.live} html={message.html}>
											{#snippet after(settled: boolean)}
												{#if settled}
													{#if message.suggestions}
														<ol class="mt-3 flex flex-col gap-2">
															{#each message.suggestions as suggestion, n (n)}
																{@const key = `${i}.${n}`}
																<li
																	class="rounded-[calc(var(--radius)*1.25)] border border-line px-3 pt-2 pb-2.5"
																>
																	<p class="flex items-center gap-2 text-[11px] text-faint">
																		<span class="tabular-nums">#{n + 1}</span>
																		{#if suggestion.kind === 'review' && onjump}
																			<button
																				type="button"
																				class="-ml-1 flex min-w-0 items-center gap-2 rounded-md px-1 hover:bg-subtle hover:text-fg"
																				title="Show {suggestion.path} in the diff"
																				onclick={() =>
																					onjump({
																						path: suggestion.path,
																						label: where(suggestion),
																						code: '',
																						...suggestion.span
																					})}
																			>
																				<span class="min-w-0 truncate font-medium text-fg"
																					>{suggestion.path}</span
																				>
																				<span class="shrink-0 tabular-nums"
																					>{where(suggestion)}</span
																				>
																			</button>
																		{:else}
																			{#if suggestion.kind === 'review'}
																				<span
																					class="min-w-0 truncate font-medium text-fg"
																					title={suggestion.path}>{suggestion.path}</span
																				>
																			{/if}
																			<span class="shrink-0 tabular-nums">{where(suggestion)}</span>
																		{/if}
																	</p>
																	<div class="prose mt-1.5 text-[13px] leading-relaxed">
																		{@html suggestion.html}
																	</div>
																	<!-- the actions after the suggestion, the review the safe one so it leads -->
																	<div
																		class="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[11px] text-faint"
																	>
																		<button
																			type="button"
																			class="hover:text-fg"
																			onclick={() => copy(copyText(suggestion), key)}
																			>{copied === key ? 'Copied' : 'Copy'}</button
																		>
																		<span class="flex-1"></span>
																		{#if threads.review}
																			{@const drafting = drafted[key]}
																			<span class="flex h-6 items-center gap-3" aria-live="polite">
																				{#if typeof drafting === 'string'}
																					{#if drafting === 'sending'}
																						Sending…
																					{:else}
																						<span class="flex items-center gap-1.5 text-muted">
																							{#if drafting === 'added'}<span
																									class="size-1.5 rounded-full bg-accent"
																								></span>{/if}
																							{drafting === 'posted' ? 'Posted' : 'In your review'}
																						</span>
																					{/if}
																				{:else}
																					{#if !threads.review.pending}
																						<button
																							type="button"
																							class="hover:text-fg"
																							title="Posts it on GitHub now"
																							onclick={() => draft(suggestion, key, true)}
																							>Comment</button
																						>
																					{/if}
																					<Button
																						size="sm"
																						title="Adds it to your pending review, only you see it until you finish the review"
																						onclick={() => draft(suggestion, key, false)}
																						>{threads.review.pending
																							? 'Add to review'
																							: 'Start a review'}</Button
																					>
																				{/if}
																			</span>
																		{/if}
																	</div>
																	{#if typeof drafted[key] === 'object'}
																		<p class="mt-1.5 text-[11px] text-del">{drafted[key].error}</p>
																	{/if}
																</li>
															{/each}
														</ol>
													{/if}
													<TurnMeta parts={meta(message)} copy={message.text}>
														{#if i === firstAnswer}{@render deleting()}{/if}
													</TurnMeta>
												{:else if message.live}
													<!-- the meta line's place, what it's on until the answer is in -->
													<Working
														label="Working for {workedFor(now - message.live.startedAt)}"
														{activity}
													/>
												{:else}
													<p class="mt-2.5 h-4"></p>
												{/if}
											{/snippet}
										</StreamText>
									</Refs>
								{/if}
							</div>
						{/if}
					{/each}
				</div>
			{/each}
		</div>

		{#if !live && lost && thread.messages.at(-1)?.role === 'user'}
			<TurnMeta parts={['This answer was interrupted']}>
				<button type="button" class="hover:text-fg" onclick={retry}>Ask again</button>
			</TurnMeta>
		{/if}
	</div>

	<!-- the follow-up field, send turns to stop while the agent answers -->
	<Composer
		error={failure}
		spent={[
			thread.sessionTokens && `${tokens(thread.sessionTokens)} tokens`,
			cost > 0 && money(cost)
		]
			.filter(Boolean)
			.join(' · ')}
	>
		{#snippet above()}<AddedLines {threads} id={thread.id} {onjump} />{/snippet}
		{#snippet below()}
			<!-- a session's, but for the mode: a chat never changes anything -->
			<AgentPickers
				repo={threads.where.repo}
				provider={thread.provider ?? 'claude'}
				model={threads.tuned[thread.id]?.model ?? thread.model ?? 'default'}
				effort={threads.tuned[thread.id]?.effort ?? thread.effort ?? 'default'}
				onmodel={(model) => (threads.tuned[thread.id] = { ...threads.tuned[thread.id], model })}
				oneffort={(effort) => (threads.tuned[thread.id] = { ...threads.tuned[thread.id], effort })}
			/>
		{/snippet}
		<ChatField
			action="Ask"
			bare
			bind:value={() => threads.replies[thread.id] ?? '', (v) => (threads.replies[thread.id] = v)}
			placeholder="Follow up"
			hints={['', '⌘↵ to send']}
			language={extensionOf(thread.anchor.path)}
			busy={sending || !!live || !!threads.uploading[thread.id]}
			onsend={(text) => send(text)}
			onstop={live ? () => threads.cancel(thread.id) : undefined}
			onimages={(files) => paste(thread.id, files)}
			attached={!!threads.images[thread.id]?.length}
		>
			{#snippet attachments()}
				<PastedImages
					images={threads.images[thread.id] ?? []}
					uploading={threads.uploading[thread.id]}
					onremove={(image) =>
						(threads.images[thread.id] = threads.images[thread.id].filter((i) => i !== image))}
				/>
			{/snippet}
		</ChatField>
	</Composer>
</section>
