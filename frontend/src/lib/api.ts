import type { Lead, Stats } from './types';

const API_BASE = import.meta.env.VITE_API_URL ?? 'http://localhost:3001';

export async function fetchLeads(params: {
	track?: string;
	min_score?: number;
	days?: number;
	rating?: 'good' | 'bad' | 'meh';
	limit?: number;
	offset?: number;
}): Promise<Lead[]> {
	const search = new URLSearchParams();
	if (params.track) search.set('track', params.track);
	if (params.min_score !== undefined) search.set('min_score', String(params.min_score));
	if (params.days !== undefined) search.set('days', String(params.days));
	if (params.rating) search.set('rating', params.rating);
	if (params.limit !== undefined) search.set('limit', String(params.limit));
	if (params.offset !== undefined) search.set('offset', String(params.offset));

	const res = await fetch(`${API_BASE}/api/leads?${search}`);
	if (!res.ok) throw new Error(`Failed to fetch leads: ${res.status}`);
	return res.json();
}

export async function rateLead(
	id: string,
	rating: Lead['rating'],
	notes?: string
): Promise<void> {
	const res = await fetch(`${API_BASE}/api/leads/${id}/rate`, {
		method: 'PATCH',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ rating, notes: notes ?? null })
	});
	if (!res.ok) throw new Error(`Failed to rate lead: ${res.status}`);
}

export async function fetchStats(): Promise<Stats> {
	const res = await fetch(`${API_BASE}/api/stats`);
	if (!res.ok) throw new Error(`Failed to fetch stats: ${res.status}`);
	return res.json();
}
