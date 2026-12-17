// The house confirmation: one sheet, mounted in the layout, that states what an action does
// and waits for a yes or no. Replaces the browser's confirm(), which can't say what follows
// and looks like the browser, not the app.

export type ConfirmRequest = {
	/** The question, as the sheet's title: "Delete mira?" */
	title: string;
	/** What happens, in plain words: the consequences, not a repeat of the title. */
	body: string;
	/** The button that goes ahead, named for the action: "Delete user". */
	confirm: string;
	/** The button that backs out. Defaults to "Cancel". */
	cancel?: string;
	/** Destructive: the confirm button takes the danger colour. */
	danger?: boolean;
};

class Confirmer {
	request = $state<ConfirmRequest | null>(null);
	#resolve: ((ok: boolean) => void) | null = null;

	/** Opens the sheet; resolves true on the confirm button, false on anything else. */
	ask(request: ConfirmRequest): Promise<boolean> {
		this.#resolve?.(false);
		this.request = request;
		return new Promise((resolve) => (this.#resolve = resolve));
	}

	answer(ok: boolean) {
		const resolve = this.#resolve;
		this.#resolve = null;
		this.request = null;
		resolve?.(ok);
	}
}

export const confirmer = new Confirmer();

/** Asks before an action: `if (!(await ask({...}))) return;` */
export const ask = (request: ConfirmRequest) => confirmer.ask(request);
