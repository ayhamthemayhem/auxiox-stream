// One short message at a time along the bottom ("Added to Late night · Undo"). It stays
// for six seconds, longer while the pointer or focus is on it. Z runs its action.
import { tick } from 'svelte';

export interface ToastAction {
	label: string;
	run: () => void;
}

interface Toast {
	id: number;
	message: string;
	action?: ToastAction;
}

const SHOW_MS = 6000;

class Toasts {
	current = $state<Toast | null>(null);
	#timer: ReturnType<typeof setTimeout> | undefined;
	#next = 1;
	#held = false;

	show(message: string, action?: ToastAction) {
		this.current = { id: this.#next++, message, action };
		this.#arm();
	}

	dismiss() {
		clearTimeout(this.#timer);
		this.current = null;
	}

	/** Pauses the timer while the listener reads or reaches for the action. */
	hold(held: boolean) {
		this.#held = held;
		if (held) clearTimeout(this.#timer);
		else this.#arm();
	}

	run() {
		const action = this.current?.action;
		this.dismiss();
		action?.run();
	}

	/** After the control that had focus went away (closing the player): focus moves to the
	 *  message's action, or to the page, never to nothing. */
	async focusAction() {
		await tick();
		// After any sheet that was open has handed focus back to its (now gone) opener.
		await new Promise((r) => requestAnimationFrame(r));
		const act = document.querySelector<HTMLElement>('.toast .act');
		(act ?? document.getElementById('main'))?.focus();
	}

	#arm() {
		clearTimeout(this.#timer);
		if (this.#held || !this.current) return;
		const id = this.current.id;
		this.#timer = setTimeout(() => {
			if (this.current?.id === id) this.current = null;
		}, SHOW_MS);
	}
}

export const toast = new Toasts();
