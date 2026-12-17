// Reordering a list by dragging an item's handle, with mouse, pen or touch alike. The list
// holds items marked `data-index`; each has a `data-handle` element (a button, so the same
// handle also moves its item with the arrow keys, which the component handles). While
// dragging, the other items slide out of the way; on release `onmove(from, to)` runs.

export interface SortableOptions {
	onmove: (from: number, to: number) => void;
}

interface Drag {
	from: number;
	to: number;
	item: HTMLElement;
	startY: number;
	rects: DOMRect[];
	pointer: number;
	moved: boolean;
}

export function sortable(list: HTMLElement, initial: SortableOptions) {
	let options = initial;
	let drag: Drag | null = null;

	const items = () => [...list.querySelectorAll<HTMLElement>(':scope > [data-index]')];

	function down(e: PointerEvent) {
		if (e.button !== 0) return;
		const handle = (e.target as HTMLElement).closest<HTMLElement>('[data-handle]');
		const item = handle?.closest<HTMLElement>('[data-index]');
		if (!handle || !item || item.parentElement !== list) return;
		e.preventDefault();
		const from = Number(item.dataset.index);
		drag = {
			from,
			to: from,
			item,
			startY: e.clientY,
			rects: items().map((el) => el.getBoundingClientRect()),
			pointer: e.pointerId,
			moved: false
		};
		handle.setPointerCapture(e.pointerId);
	}

	function move(e: PointerEvent) {
		const d = drag;
		if (!d || e.pointerId !== d.pointer) return;
		const dy = e.clientY - d.startY;
		if (!d.moved && Math.abs(dy) < 4) return;
		if (!d.moved) {
			d.moved = true;
			list.classList.add('sorting');
			d.item.classList.add('dragging');
		}
		d.item.style.transform = `translateY(${dy}px)`;
		const own = d.rects[d.from];
		const mid = own.top + own.height / 2 + dy;
		let to = d.from;
		d.rects.forEach((r, i) => {
			const centre = r.top + r.height / 2;
			if (i < d.from && mid < centre) to = Math.min(to, i);
			if (i > d.from && mid > centre) to = Math.max(to, i);
		});
		d.to = to;
		items().forEach((el, i) => {
			if (i === d.from) return;
			let shift = 0;
			if (d.from < to && i > d.from && i <= to) shift = -own.height;
			if (d.from > to && i >= to && i < d.from) shift = own.height;
			el.style.transform = shift ? `translateY(${shift}px)` : '';
		});
	}

	function up(e: PointerEvent) {
		const d = drag;
		if (!d || e.pointerId !== d.pointer) return;
		drag = null;
		list.classList.remove('sorting');
		items().forEach((el) => {
			el.style.transform = '';
			el.classList.remove('dragging');
		});
		if (d.moved && d.from !== d.to) options.onmove(d.from, d.to);
	}

	list.addEventListener('pointerdown', down);
	list.addEventListener('pointermove', move);
	list.addEventListener('pointerup', up);
	list.addEventListener('pointercancel', up);
	return {
		update(next: SortableOptions) {
			options = next;
		},
		destroy() {
			list.removeEventListener('pointerdown', down);
			list.removeEventListener('pointermove', move);
			list.removeEventListener('pointerup', up);
			list.removeEventListener('pointercancel', up);
		}
	};
}

/** The new index for an arrow-key move, or null when the key does not move the item. */
export function keyMove(e: KeyboardEvent, index: number, length: number): number | null {
	let to: number | null = null;
	if (e.key === 'ArrowUp') to = index - 1;
	else if (e.key === 'ArrowDown') to = index + 1;
	else if (e.key === 'Home') to = 0;
	else if (e.key === 'End') to = length - 1;
	if (to === null || to < 0 || to >= length || to === index) return null;
	e.preventDefault();
	return to;
}
