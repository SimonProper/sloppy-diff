import { query } from '$app/server';
import { fenceLanguage, tokenRanges } from '$lib/server/highlight';

/** [start, end, type] of the tokens in code typed in a fence naming `lang`, none without a grammar. */
export const codeTokens = query('unchecked', ({ lang, text }: { lang: string; text: string }) => {
	const language = fenceLanguage(lang);
	try {
		return language ? tokenRanges(language, text) : [];
	} catch {
		return [];
	}
});
