import { prefersReducedMotion } from 'svelte/motion';

/**
 * A Svelte transition's duration, or none when the visitor asked for less motion. CSS
 * animations follow the reduced-motion rule in app.css; Svelte's transitions run in script
 * and need telling.
 */
export function ms(duration: number): number {
	return prefersReducedMotion.current ? 0 : duration;
}
