export interface Command {
	label: string;
	group: string;
	key?: string;
	run: () => void;
}

/** Only the mounted reader can offer actions for the current conversation. */
export const commands = $state({ reader: [] as Command[] });
