// One Tab stop for a list of rows (a tracklist): the row controls take tabindex -1 except
// the current one; ↑ and ↓ move between rows, ← and → across a row's controls, Home and
// End to the first and last row. Rows are the elements matching `row`; their controls are
// the buttons, links and checkboxes (select mode) in them, menus excluded.

const CONTROLS = 'button, a[href], input[type="checkbox"]';

export function roving(node: HTMLElement, row = '.row') {
	let current: HTMLElement | null = null;

	const rows = () =>
		[...node.querySelectorAll<HTMLElement>(row)].filter((r) => controls(r).length > 0);
	const controls = (r: HTMLElement) =>
		[...r.querySelectorAll<HTMLElement>(CONTROLS)].filter(
			(el) => !el.closest('[role="menu"], [popover]') && el.getClientRects().length > 0
		);
	const all = () => rows().flatMap(controls);

	function sync() {
		const list = all();
		if (!current || !list.includes(current)) current = list[0] ?? null;
		for (const el of list) {
			const want = el === current ? 0 : -1;
			if (el.tabIndex !== want) el.tabIndex = want;
		}
	}

	function move(to: HTMLElement | undefined) {
		if (!to) return;
		current = to;
		sync();
		to.focus();
	}

	function onfocusin(e: FocusEvent) {
		const t = e.target as HTMLElement;
		if (all().includes(t) && t !== current) {
			current = t;
			sync();
		}
	}

	function onkeydown(e: KeyboardEvent) {
		if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
		const t = e.target as HTMLElement;
		const list = rows();
		const r = list.findIndex((x) => x.contains(t));
		if (r < 0) return;
		const items = controls(list[r]);
		const i = items.indexOf(t);
		if (i < 0) return;
		const at = (k: number) => {
			const c = controls(list[k]);
			return c[Math.min(i, c.length - 1)];
		};
		let to: HTMLElement | undefined;
		if (e.key === 'ArrowRight') to = items[i + 1];
		else if (e.key === 'ArrowLeft') to = items[i - 1];
		else if (e.key === 'ArrowDown') to = list[r + 1] && at(r + 1);
		else if (e.key === 'ArrowUp') to = list[r - 1] && at(r - 1);
		else if (e.key === 'Home') to = controls(list[0])[0];
		else if (e.key === 'End') to = controls(list[list.length - 1])[0];
		else return;
		// Handled here, also at the ends, so the page's ← → seek keys stay out of the list.
		e.preventDefault();
		move(to);
	}

	const observer = new MutationObserver(sync);
	observer.observe(node, { childList: true, subtree: true });
	node.addEventListener('focusin', onfocusin);
	node.addEventListener('keydown', onkeydown);
	sync();

	return {
		destroy() {
			observer.disconnect();
			node.removeEventListener('focusin', onfocusin);
			node.removeEventListener('keydown', onkeydown);
		}
	};
}
