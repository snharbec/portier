const labels = {
	from: 'From', to: 'To', subject: 'Subject', note: 'Note', received: 'Received', attachment: 'Attachments'
};
type Field = keyof typeof labels;

export interface Filter {
	field: Field;
	label: string;
	start: number;
	end: number;
}

/** Keep offsets in the original query: removing a filter must not rewrite quoted free text. */
export function filtersIn(query: string): Filter[] {
	const filters: Filter[] = [];
	const tokens = [...query.matchAll(/(?:[^\s"]+|"[^"]*"?)+/gu)];
	for (let i = 0; i < tokens.length; i++) {
		const token = tokens[i];
		const match = /^(from|to|subject|title|notes?|received|attachments?):(.*)$/is.exec(token[0].replaceAll('"', ''));
		if (!match) continue;
		const key = match[1].toLowerCase();
		const field = (key === 'title' ? 'subject' : key.replace(/s$/, '')) as Field;
		let value = match[2];
		if (!value && !['attachment', 'note', 'received'].includes(field)) continue;
		// Like the server, accept both received:last month and received:"last month".
		if (field === 'received' && /^(last|this)$/i.test(value)) {
			const next = tokens[i + 1]?.[0].replaceAll('"', '');
			if (next && /^(week|month|year)$/i.test(next)) {
				value += ` ${next}`;
				i++;
			}
		}
		let label = `${labels[field]}: ${value}`;
		if (field === 'note' && !value) label = 'Has a note';
		if (field === 'attachment') {
			if (/^(true|yes|1|)$/i.test(value)) label = 'Has attachments';
			if (/^(false|no|0)$/i.test(value)) label = 'No attachments';
		}
		filters.push({ field, label, start: token.index, end: tokens[i].index + tokens[i][0].length });
	}
	return filters;
}

export function withoutFilters(query: string, filters: Filter[]) {
	for (let i = filters.length - 1; i >= 0; i--) {
		const { start, end } = filters[i];
		query = `${query.slice(0, start).trimEnd()} ${query.slice(end).trimStart()}`;
	}
	return query.trim();
}

export function addFilters(query: string, values: Partial<Record<Field, string>>) {
	// Attachment is a single switch: adding the opposite value would match all mail.
	if (values.attachment) query = withoutFilters(query, filtersIn(query).filter((f) => f.field === 'attachment'));
	const terms = [query.trim()];
	for (const [field, raw] of Object.entries(values)) {
		const value = raw.trim();
		terms.push(`${field}:${/\s/.test(value) ? `"${value}"` : value}`);
	}
	return terms.join(' ').trim();
}
