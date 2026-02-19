export interface Lead {
	id: string;
	source_doc_id: string | null;
	track: 'buyer' | 'partner';

	company_name: string | null;
	person_name: string | null;
	person_role: string | null;
	contact_url: string | null;
	employee_est: number | null;
	industry_hint: string | null;
	location_hint: string | null;

	signals_matched: SignalMatch[];
	pain_tags: string[];
	why_now: string;

	score_signal: number;
	score_fit: number;
	score_reach: number;
	score_recency: number;
	score_total: number;

	rating: 'good' | 'bad' | 'meh' | null;
	notes: string | null;
	outcome: string | null;

	signal_date: string | null;
	created_at: string;
}

export interface SignalMatch {
	id: string;
	confidence: number;
	evidence_snippet: string;
}

export interface Stats {
	ingested_today: number;
	above_threshold: number;
	precision_7d: number | null;
}
