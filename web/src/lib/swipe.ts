import { api } from './api.ts';
import { app, notify, refreshCounts } from './app.svelte.ts';

export type SwipeAction = 'read' | 'archive' | 'move' | 'trash';

/**
 * A touch in the frame that shows a mail's text, passed on to the page as an event of this name
 * on `window`: the frame's own touches never reach the page, and a swipe sideways over the text
 * should still go to the next or previous mail. Positions are in the page's coordinates.
 */
export const FRAME_TOUCH = 'portier:frametouch';
export interface FrameTouch {
	phase: 'start' | 'move' | 'end';
	/** Fingers on the screen. */
	count: number;
	x: number;
	y: number;
	/** The element in the frame that was touched. */
	target: EventTarget | null;
}

/** Every action a slide can be given, in the order they are offered. */
export const swipeActions: { id: SwipeAction; name: string }[] = [
	{ id: 'read', name: 'Mark as seen or unseen' },
	{ id: 'archive', name: 'Archive' },
	{ id: 'move', name: 'Move to folder' },
	{ id: 'trash', name: 'Move to Trash' }
];

export interface Target {
	threadIds?: number[];
	messageIds?: number[];
}

/** Runs one of the server's mail actions, says what happened (with Undo) and reloads the lists. */
export async function mailAction(
	action: 'read' | 'unread' | 'important' | 'unimportant' | 'delay' | 'undelay' | 'archive' | 'trash' | 'untrash' | 'move',
	target: Target,
	done: string,
	extra: Record<string, unknown> = {}
) {
	const answer = await api.post<{ undo?: string }>('/mail/actions', {
		action,
		thread_ids: target.threadIds ?? [],
		message_ids: target.messageIds ?? [],
		...extra
	});
	notify(done, answer.undo);
	app.tick += 1;
	refreshCounts().catch(() => {});
}

export type FolderChoice = { accountId: number; folder: string } | null;

/** What a slide does to one row. `chooseFolder` opens the folder picker. */
export async function swipeMail(
	action: SwipeAction,
	mail: Target & { accountId: number; unread: boolean; what: string },
	chooseFolder: (accountIds: number[], what: string) => Promise<FolderChoice>
) {
	try {
		if (action === 'read') {
			if (mail.unread) await mailAction('read', mail, `Marked as seen: ${mail.what}`);
			else await mailAction('unread', mail, `Marked as unseen: ${mail.what}`);
		} else if (action === 'archive') {
			await mailAction('archive', mail, `Archived: ${mail.what}`);
		} else if (action === 'trash') {
			await mailAction('trash', mail, `Moved to Trash: ${mail.what}`);
		} else {
			const choice = await chooseFolder([mail.accountId], mail.what);
			if (choice) {
				await mailAction('move', mail, `Moved to ${choice.folder}: ${mail.what}`, {
					account_id: choice.accountId,
					folder: choice.folder
				});
			}
		}
	} catch (e) {
		notify((e as Error).message);
	}
}

export function swipeLabel(action: SwipeAction, unread: boolean): string {
	if (action === 'read') return unread ? 'Mark as seen' : 'Mark as unseen';
	if (action === 'archive') return 'Archive';
	return action === 'trash' ? 'Move to Trash' : 'Move to folder';
}
