/* biome-ignore-all lint/suspicious/noExplicitAny: using browser-specific API */

const PIXEL_RATIO = (() => {
	const ctx = document.createElement('canvas').getContext('2d');
	if (!ctx) return 1;
	const dpr = window.devicePixelRatio || 1;
	const bsr =
		(ctx as any).webkitBackingStorePixelRatio ||
		(ctx as any).mozBackingStorePixelRatio ||
		(ctx as any).msBackingStorePixelRatio ||
		(ctx as any).oBackingStorePixelRatio ||
		(ctx as any).backingStorePixelRatio ||
		1;
	return dpr / bsr;
})();

export function createHiDPICanvas(
	w: number,
	h: number,
	canvas: HTMLCanvasElement | null = null,
	ratio: number = PIXEL_RATIO,
) {
	const el = canvas ?? document.createElement('canvas');
	el.width = w * ratio;
	el.height = h * ratio;
	el.style.width = `${w}px`;
	el.style.height = `${h}px`;
	el.getContext('2d')?.setTransform(ratio, 0, 0, ratio, 0, 0);
	return el;
}
