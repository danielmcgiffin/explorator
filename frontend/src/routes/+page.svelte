<script lang="ts">
	import { onDestroy } from 'svelte';
	import { fetchLeads, fetchStats, rateLead } from '$lib/api';
	import type { Lead, Stats } from '$lib/types';

	type Track = 'buyer' | 'partner';
	type LaneId = 'unrated' | 'bad' | 'meh' | 'good';

	interface Lane {
		id: LaneId;
		title: string;
		subtitle: string;
		rating: Lead['rating'];
	}

	const lanes: Lane[] = [
		{ id: 'unrated', title: 'Leads', subtitle: 'Unreviewed queue', rating: null },
		{ id: 'bad', title: 'No', subtitle: 'Not worth pursuing', rating: 'bad' },
		{ id: 'meh', title: 'Maybe', subtitle: 'Needs follow-up context', rating: 'meh' },
		{ id: 'good', title: 'Yes', subtitle: 'High-priority outreach', rating: 'good' }
	];

	const painTagColors: Record<string, string> = {
		'shadow-ops': '#e74c3c',
		'doc-graveyard': '#8e44ad',
		'heroic-ops': '#e67e22',
		'frankenstein-systems': '#2ecc71',
		'delegation-trap': '#3498db',
		'onboarding-black-hole': '#1abc9c',
		'coordination-tax': '#f39c12',
		'scaling-wall': '#e91e63',
		'tool-gap': '#9b59b6',
		'delivery-scaling': '#00bcd4',
		productizing: '#ff9800'
	};

	let track = $state<Track>('buyer');
	let minScore = $state(60);
	let days = $state(30);
	let leads = $state<Lead[]>([]);
	let stats = $state<Stats | null>(null);
	let loading = $state(false);
	let savingLeadId = $state<string | null>(null);
	let draggedLeadId = $state<string | null>(null);
	let overLaneId = $state<LaneId | null>(null);
	let loadError = $state<string | null>(null);
	let rateErrorByLead = $state<Record<string, string>>({});
	let workflowNotice = $state<string | null>(null);
	const rateErrorTimers: Record<string, ReturnType<typeof setTimeout>> = {};

	const leadsByLane = $derived.by(() => {
		const grouped: Record<LaneId, Lead[]> = {
			unrated: [],
			bad: [],
			meh: [],
			good: []
		};
		for (const lead of leads) {
			grouped[laneForLead(lead)].push(lead);
		}
		return grouped;
	});

	$effect(() => {
		track;
		minScore;
		days;
		void loadLeads();
	});

	onDestroy(() => {
		for (const timer of Object.values(rateErrorTimers)) {
			clearTimeout(timer);
		}
		for (const key of Object.keys(rateErrorTimers)) {
			delete rateErrorTimers[key];
		}
	});

	function laneForLead(lead: Lead): LaneId {
		if (lead.rating === 'bad') return 'bad';
		if (lead.rating === 'meh') return 'meh';
		if (lead.rating === 'good') return 'good';
		return 'unrated';
	}

	function ratingForLane(laneId: LaneId): Lead['rating'] {
		switch (laneId) {
			case 'bad':
				return 'bad';
			case 'meh':
				return 'meh';
			case 'good':
				return 'good';
			default:
				return null;
		}
	}

	function clearRateError(leadId: string) {
		const existingTimer = rateErrorTimers[leadId];
		if (existingTimer) {
			clearTimeout(existingTimer);
			delete rateErrorTimers[leadId];
		}
		if (!(leadId in rateErrorByLead)) return;
		const next = { ...rateErrorByLead };
		delete next[leadId];
		rateErrorByLead = next;
	}

	function setRateError(leadId: string, message: string) {
		clearRateError(leadId);
		rateErrorByLead = { ...rateErrorByLead, [leadId]: message };
		const timer = setTimeout(() => {
			const next = { ...rateErrorByLead };
			delete next[leadId];
			rateErrorByLead = next;
			delete rateErrorTimers[leadId];
		}, 4000);
		rateErrorTimers[leadId] = timer;
	}

	async function loadLeads() {
		loading = true;
		loadError = null;
		try {
			[leads, stats] = await Promise.all([
				fetchLeads({ track, min_score: minScore, days, limit: 200 }),
				fetchStats()
			]);
		} catch (e) {
			const detail = e instanceof Error ? e.message : 'unknown error';
			loadError = `Failed to load leads. Is the backend running? (${detail})`;
		} finally {
			loading = false;
		}
	}

	function retryLoad() {
		loadError = null;
		void loadLeads();
	}

	async function moveLeadToLane(leadId: string, laneId: LaneId) {
		const lead = leads.find((candidate) => candidate.id === leadId);
		if (!lead) return;

		const nextRating = ratingForLane(laneId);
		if (lead.rating === nextRating) return;

		const previousRating = lead.rating;
		leads = leads.map((candidate) =>
			candidate.id === leadId ? { ...candidate, rating: nextRating } : candidate
		);
		savingLeadId = leadId;
		clearRateError(leadId);

		try {
			await rateLead(leadId, nextRating, lead.notes ?? undefined);
			clearRateError(leadId);
			workflowNotice = workflowMessage(nextRating);
		} catch (e) {
			leads = leads.map((candidate) =>
				candidate.id === leadId ? { ...candidate, rating: previousRating } : candidate
			);
			const detail = e instanceof Error ? e.message : 'unknown error';
			setRateError(leadId, `Failed to save rating: ${detail}`);
		} finally {
			savingLeadId = null;
		}
	}

	function workflowMessage(rating: Lead['rating']): string {
		switch (rating) {
			case 'good':
				return 'Yes workflow triggered.';
			case 'meh':
				return 'Maybe workflow triggered.';
			case 'bad':
				return 'No workflow triggered.';
			default:
				return 'Lead returned to queue.';
		}
	}

	function handleDragStart(event: DragEvent, leadId: string) {
		draggedLeadId = leadId;
		if (event.dataTransfer) {
			event.dataTransfer.setData('application/x-explorator-lead', leadId);
			event.dataTransfer.setData('text/plain', leadId);
			event.dataTransfer.effectAllowed = 'move';
		}
	}

	function handleDragEnd() {
		draggedLeadId = null;
		overLaneId = null;
	}

	function handleLaneDragOver(event: DragEvent, laneId: LaneId) {
		event.preventDefault();
		overLaneId = laneId;
		if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
	}

	function handleLaneDrop(event: DragEvent, laneId: LaneId) {
		event.preventDefault();
		overLaneId = null;

		const droppedId =
			event.dataTransfer?.getData('application/x-explorator-lead') ||
			event.dataTransfer?.getData('text/plain') ||
			draggedLeadId;
		if (!droppedId) return;

		void moveLeadToLane(droppedId, laneId);
	}
</script>

<main>
	<header>
		<h1>EXPLORATOR</h1>
		<nav>
			<button class:active={track === 'buyer'} onclick={() => (track = 'buyer')}>Buyers</button>
			<button class:active={track === 'partner'} onclick={() => (track = 'partner')}>Partners</button>
		</nav>
		<div class="filters">
			<select bind:value={days}>
				<option value={1}>Today</option>
				<option value={7}>7d</option>
				<option value={30}>30d</option>
			</select>
			<label>
				Min score: {minScore}
				<input type="range" min="0" max="100" bind:value={minScore} />
			</label>
		</div>
	</header>

	{#if loading}
		<p class="status">Loading board...</p>
	{:else}
		{#if loadError}
			<div class="error-banner">
				<span>{loadError}</span>
				<button onclick={retryLoad}>Retry</button>
			</div>
		{/if}

		<p class="status">
			{leads.length} leads · {leadsByLane.unrated.length} in queue · drag cards between lanes
			{#if stats?.precision_7d != null}
				&nbsp;&middot;&nbsp; precision (7d): {stats.precision_7d.toFixed(0)}%
			{/if}
		</p>

		{#if workflowNotice}
			<p class="status notice">{workflowNotice}</p>
		{/if}

		<div class="board">
			{#each lanes as lane (lane.id)}
				<section
					class="lane {lane.id}"
					aria-label={`${lane.title} lane`}
					class:over={overLaneId === lane.id}
					ondragover={(event) => handleLaneDragOver(event, lane.id)}
					ondrop={(event) => handleLaneDrop(event, lane.id)}
				>
					<div class="lane-header">
						<h2>{lane.title}</h2>
						<span class="lane-count">{leadsByLane[lane.id].length}</span>
					</div>
					<p class="lane-subtitle">{lane.subtitle}</p>

					<div class="lane-body">
						{#if leadsByLane[lane.id].length === 0}
							<div class="lane-empty">Drop cards here</div>
						{/if}

						{#each leadsByLane[lane.id] as lead (lead.id)}
							<article
								class="lead-card"
								class:dimmed={lead.score_reach <= 1}
								class:saving={savingLeadId === lead.id}
								draggable="true"
								ondragstart={(event) => handleDragStart(event, lead.id)}
								ondragend={handleDragEnd}
							>
								<div class="card-header">
									<span class="score">{lead.score_total}</span>
									<span class="identity">
										{lead.company_name ?? ''}
										{#if lead.person_name}— {lead.person_name}{/if}
										{#if lead.person_role}, {lead.person_role}{/if}
									</span>
								</div>

								<div class="signals">
									{#each lead.signals_matched as sig (`${sig.id}-${sig.confidence}`)}
										<span class="signal">{sig.id} ({sig.confidence.toFixed(2)})</span>
									{/each}
								</div>

								<div class="tags">
									{#each lead.pain_tags as tag (`${lead.id}-${tag}`)}
										<span class="tag" style="background:{painTagColors[tag] ?? '#666'}">{tag}</span>
									{/each}
								</div>

								{#if lead.signals_matched.length > 0}
									<blockquote>{lead.signals_matched[0].evidence_snippet}</blockquote>
								{/if}

								<p class="why-now">{lead.why_now}</p>

								<div class="score-breakdown">
									Signal: {lead.score_signal} | Fit: {lead.score_fit} | Reach: {lead.score_reach} |
									Recency: {lead.score_recency}
								</div>

									<div class="actions">
										{#if lead.contact_url}
											<a href={lead.contact_url} target="_blank" rel="noopener">Contact</a>
										{/if}
										<button disabled={savingLeadId === lead.id} class:selected={lead.rating === null} onclick={() => void moveLeadToLane(lead.id, 'unrated')}>Queue</button>
										<button disabled={savingLeadId === lead.id} class:selected={lead.rating === 'bad'} onclick={() => void moveLeadToLane(lead.id, 'bad')}>No</button>
										<button disabled={savingLeadId === lead.id} class:selected={lead.rating === 'meh'} onclick={() => void moveLeadToLane(lead.id, 'meh')}>Maybe</button>
										<button disabled={savingLeadId === lead.id} class:selected={lead.rating === 'good'} onclick={() => void moveLeadToLane(lead.id, 'good')}>Yes</button>
									</div>
									{#if rateErrorByLead[lead.id]}
										<p class="card-error">{rateErrorByLead[lead.id]}</p>
									{/if}
								</article>
						{/each}
					</div>
				</section>
			{/each}
		</div>

		{#if stats}
			<footer>
				Ingested: {stats.ingested_today} | Above threshold: {stats.above_threshold}
				{#if stats.precision_7d != null}
					| Precision (7d): {stats.precision_7d.toFixed(0)}%
				{/if}
			</footer>
		{/if}
	{/if}
</main>

<style>
	:global(body) {
		margin: 0;
		font-family: system-ui, -apple-system, sans-serif;
		background: radial-gradient(circle at 0% 0%, #141a24 0%, #090c12 45%, #050608 100%);
		color: #e7edf8;
	}

	main {
		max-width: 1500px;
		margin: 0 auto;
		padding: 1rem;
	}

	header {
		display: flex;
		align-items: center;
		gap: 1rem;
		flex-wrap: wrap;
		margin-bottom: 1rem;
	}

	h1 {
		font-size: 1.15rem;
		letter-spacing: 0.12em;
		color: #fff;
		margin: 0;
	}

	nav button {
		background: #101623;
		border: 1px solid #243048;
		color: #a7b5cf;
		padding: 0.4rem 1rem;
		cursor: pointer;
		border-radius: 6px;
	}

	nav button.active {
		background: #1b2438;
		color: #fff;
		border-color: #3e5f94;
	}

	.filters {
		display: flex;
		gap: 1rem;
		align-items: center;
		margin-left: auto;
	}

	select,
	input[type='range'] {
		background: #101623;
		color: #d4dded;
		border: 1px solid #243048;
		padding: 0.3rem;
		border-radius: 4px;
	}

	.status {
		color: #93a3bf;
		font-size: 0.9rem;
	}

	.status.notice {
		color: #7fd2c0;
	}

	.status.error {
		color: #ff7d7d;
	}

	.error-banner {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.75rem;
		background: #321217;
		border: 1px solid #7a2732;
		color: #ffc5cc;
		padding: 0.6rem 0.75rem;
		border-radius: 8px;
		margin-bottom: 0.6rem;
	}

	.error-banner button {
		background: #441a21;
		border: 1px solid #a03d4b;
		color: #ffd9de;
		padding: 0.25rem 0.55rem;
		border-radius: 4px;
		cursor: pointer;
	}

	.board {
		display: grid;
		grid-template-columns: repeat(4, minmax(260px, 1fr));
		gap: 0.75rem;
		align-items: start;
	}

	.lane {
		background: linear-gradient(180deg, #0f1521 0%, #0b1019 100%);
		border: 1px solid #243048;
		border-radius: 10px;
		padding: 0.65rem;
		min-height: 60vh;
	}

	.lane.over {
		border-color: #67a2ff;
		box-shadow: 0 0 0 1px #67a2ff;
	}

	.lane-header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		margin-bottom: 0.3rem;
	}

	.lane-header h2 {
		font-size: 0.95rem;
		letter-spacing: 0.03em;
		margin: 0;
	}

	.lane-count {
		background: #1f2a41;
		border: 1px solid #304468;
		color: #d4dded;
		font-size: 0.78rem;
		padding: 0.1rem 0.45rem;
		border-radius: 999px;
	}

	.lane-subtitle {
		margin: 0 0 0.55rem;
		font-size: 0.73rem;
		color: #94a4c2;
	}

	.lane-body {
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		min-height: 5rem;
	}

	.lane-empty {
		border: 1px dashed #2f4468;
		border-radius: 8px;
		padding: 0.8rem;
		font-size: 0.8rem;
		color: #7891bb;
		text-align: center;
	}

	.lead-card {
		background: #0d1320;
		border: 1px solid #1f2c42;
		border-radius: 8px;
		padding: 0.75rem;
	}

	.lead-card.saving {
		opacity: 0.65;
	}

	.lead-card.dimmed {
		opacity: 0.52;
	}

	.card-header {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		margin-bottom: 0.45rem;
	}

	.score {
		font-size: 1.1rem;
		font-weight: 700;
		color: #fff;
		min-width: 2.1rem;
	}

	.identity {
		flex: 1;
		font-size: 0.9rem;
		font-weight: 500;
	}

	.signals {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin-bottom: 0.4rem;
	}

	.signal {
		font-size: 0.72rem;
		color: #a6b6d4;
	}

	.tags {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
		margin-bottom: 0.5rem;
	}

	.tag {
		font-size: 0.68rem;
		padding: 0.13rem 0.45rem;
		border-radius: 9px;
		color: #fff;
		font-weight: 600;
	}

	blockquote {
		border-left: 3px solid #304468;
		margin: 0.45rem 0;
		padding: 0.35rem 0.55rem;
		font-size: 0.79rem;
		color: #c2d1eb;
	}

	.why-now {
		font-size: 0.8rem;
		color: #d5deef;
		margin: 0.35rem 0;
	}

	.score-breakdown {
		font-size: 0.74rem;
		color: #9fb0ce;
		margin-bottom: 0.55rem;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		align-items: center;
	}

	.actions a,
	.actions button {
		background: #141f33;
		border: 1px solid #2a3f63;
		color: #cad8f1;
		padding: 0.25rem 0.5rem;
		border-radius: 4px;
		font-size: 0.74rem;
		cursor: pointer;
		text-decoration: none;
	}

	.actions button.selected {
		background: #203153;
		border-color: #4a74b2;
		color: #fff;
	}

	.actions button:disabled {
		opacity: 0.55;
		cursor: not-allowed;
	}

	.card-error {
		margin: 0.4rem 0 0;
		font-size: 0.74rem;
		color: #ff8f9a;
	}

	footer {
		margin-top: 0.85rem;
		font-size: 0.83rem;
		color: #90a1bf;
	}

	@media (max-width: 1260px) {
		.board {
			grid-template-columns: repeat(2, minmax(260px, 1fr));
		}
	}

	@media (max-width: 780px) {
		.filters {
			margin-left: 0;
		}

		.board {
			grid-template-columns: 1fr;
		}
	}
</style>
