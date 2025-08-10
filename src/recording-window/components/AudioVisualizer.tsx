import { useEffect, useRef } from 'react';
import { createHiDPICanvas } from '../../lib/create-hidpi-canvas';
import { useAudioLevel } from '../../state';

type Props = {
	bars?: number; // odd count
	width?: number; // css px
	height?: number; // css px
	color?: string; // hex
	debug?: boolean;
	loading?: boolean;
};

type BarState = {
	height: number;
	velocity: number;
	targetHeight: number;
	isActive: boolean;
	activationTime: number;
};

const debugBars = [
	{ start: 0, end: 60, strength: 0.9950451892401551 },
	{ start: 68, end: 136, strength: 0.960458758485328 },
	{ start: 144, end: 190, strength: 0.7885713733257351 },
	{ start: 198, end: 258, strength: 0.7554391782589363 },
];

export function AudioVisualizer({ bars = 120, width = 1200, height = 160, color = '#000000', debug = false, loading = false }: Props) {
	const containerRef = useRef<HTMLDivElement | null>(null);
	const canvasRef = useRef<HTMLCanvasElement | null>(null);
	const barStates = useRef<BarState[]>(
		Array(bars)
			.fill(null)
			.map(() => ({
				height: 0,
				velocity: 0,
				targetHeight: 0,
				isActive: false,
				activationTime: 0,
			})),
	);
	const currentLevel = useRef(0);
	const raf = useRef<number>();
	const lastActivationTime = useRef(0);
	const activeRanges = useRef<Array<{ start: number; end: number; strength: number }>>([]);

	useAudioLevel((lvl: number) => {
		// scale to 0-1 range
		currentLevel.current = lvl / 100;
	});

	// init canvas once
	useEffect(() => {
		if (!containerRef.current) return;

		const canvas = createHiDPICanvas(width, height);
		canvasRef.current = canvas;
		containerRef.current.appendChild(canvas);

		const ctx = canvas.getContext('2d')!;
		const gap = 2;
		const barWidth = (width - gap * (bars - 1)) / bars;
		const centerY = height / 2;

		// spring physics constants
		const riseStiffness = 0.25; // faster rise
		const fallStiffness = 0.08; // slower fall
		const springDamping = 0.88;
		const minBarHeight = 2;

		let frameCount = 0;

		function activateRandomRanges(time: number) {
			// activate new ranges every 500-1000ms
			if (time - lastActivationTime.current > 500 + Math.random() * 500) {
				lastActivationTime.current = time;

				// clear old ranges
				activeRanges.current = [];

				// create 1-4 new active ranges
				const numRanges = 1 + Math.floor(Math.random() * 4);

				if (numRanges === 1) {
					// single range takes 100% of bars
					const strength = 0.7 + Math.random() * 0.3;
					activeRanges.current.push({ start: 0, end: bars, strength });
				} else {
					// multiple ranges: distribute 90% of bars (10% for gaps)
					const availableBars = Math.floor(bars * 0.9);
					const gapSize = Math.floor((bars * 0.1) / (numRanges - 1));

					// generate random range sizes that sum to availableBars
					const rangeSizes: number[] = [];
					let remaining = availableBars;

					for (let i = 0; i < numRanges - 1; i++) {
						const minSize = Math.floor(availableBars * 0.15); // at least 15% each
						const maxSize = Math.floor(remaining - (numRanges - i - 1) * minSize);
						const size = minSize + Math.floor(Math.random() * (maxSize - minSize + 1));
						rangeSizes.push(size);
						remaining -= size;
					}
					rangeSizes.push(remaining); // last range gets remainder

					// place ranges with gaps
					let currentPos = 0;
					for (let i = 0; i < numRanges; i++) {
						const size = rangeSizes[i];
						const strength = 0.7 + Math.random() * 0.3;

						activeRanges.current.push({
							start: currentPos,
							end: currentPos + size,
							strength,
						});

						currentPos += size;
						if (i < numRanges - 1) {
							currentPos += gapSize; // add gap
						}
					}
				}

				// update bar activation states
				barStates.current.forEach((bar, i) => {
					const wasActive = bar.isActive;
					bar.isActive = activeRanges.current.some((range) => i >= range.start && i < range.end);

					if (!wasActive && bar.isActive) {
						bar.activationTime = time;
					}
				});

				console.log(activeRanges.current);
			}
		}

		function updateBarPhysics(bar: BarState, index: number, time: number) {
			if (!bar.isActive) {
				// inactive bars slowly return to minimum height
				bar.targetHeight = minBarHeight;
			} else {
				// find which range this bar belongs to
				const range = activeRanges.current.find((r) => index >= r.start && index < r.end);
				bar.targetHeight = calculateBarHeight(index, range, time, false); // isDebug = false
			}

			// spring physics with different speeds for rise vs fall
			const isRising = bar.targetHeight > bar.height;
			const stiffness = isRising ? riseStiffness : fallStiffness;

			const force = (bar.targetHeight - bar.height) * stiffness;
			bar.velocity += force;

			// apply different damping for fall (more gradual)
			const damping = isRising ? springDamping : springDamping * 0.95;
			bar.velocity *= damping;

			bar.height += bar.velocity;

			// ensure minimum height
			bar.height = Math.max(minBarHeight, bar.height);
		}

		function calculateBarHeight(index: number, range: { start: number; end: number; strength: number } | undefined, time: number, isDebug = false) {
			// global position factor: bars closer to center rise higher
			const centerIndex = (bars - 1) / 2;
			const distanceFromCenter = Math.abs(index - centerIndex);
			const maxDistance = centerIndex;
			const globalPositionFactor = Math.cos((distanceFromCenter / maxDistance) * (Math.PI / 2));

			if (!range) {
				// check for nearby ranges to create smooth blending
				const blendDistance = 3; // bars to blend over
				let blendFactor = 0;
				
				for (const r of activeRanges.current) {
					const distanceToStart = Math.abs(index - r.start);
					const distanceToEnd = Math.abs(index - r.end);
					const minDistance = Math.min(distanceToStart, distanceToEnd);
					
					if (minDistance <= blendDistance) {
						const blend = Math.cos((minDistance / blendDistance) * (Math.PI / 2));
						blendFactor = Math.max(blendFactor, blend * 0.3); // max 30% of range height
					}
				}
				
				if (blendFactor > 0) {
					const maxHeight = height * 0.8;
					return minBarHeight + (blendFactor * globalPositionFactor * maxHeight);
				}
				
				return minBarHeight;
			}

			// calculate position within range
			const positionInRange = (index - range.start) / (range.end - range.start);

			// local range position factor with edge blending
			const distanceFromRangeCenter = Math.abs(positionInRange - 0.5);
			const baseCurve = Math.cos(distanceFromRangeCenter * Math.PI) * 0.35 + 0.65;
			
			// smooth edge blending - reduce height near edges
			const edgeBlendDistance = 12; // bars from edge to start blending
			const rangeSize = range.end - range.start;
			const distanceFromEdge = Math.min(index - range.start, range.end - 1 - index);
			const edgeBlendFactor = distanceFromEdge < edgeBlendDistance 
				? Math.sin((distanceFromEdge / edgeBlendDistance) * (Math.PI / 2))
				: 1.0;
			
			// noise calculation (static for debug, dynamic for normal)
			const noise = isDebug 
				? Math.sin(index * 0.1) * 0.15 
				: Math.sin(index * 0.1 + time * 0.002) * 0.15;
			const rangePositionFactor = Math.max(0.2, Math.min(1.0, baseCurve + noise)) * edgeBlendFactor;

			// ripple calculation (static peak for debug, dynamic for normal)
			let rippleAmount = 1.0;
			if (!isDebug) {
				const bar = barStates.current[index];
				const timeSinceActivation = (time - bar.activationTime) / 1000;
				const ripplePhase = timeSinceActivation * 3 + positionInRange * Math.PI;
				const baseRipple = Math.sin(ripplePhase) * 0.3 + 0.7;
				const secondaryRipple = Math.sin(ripplePhase * 1.7 + index * 0.1) * 0.15;
				rippleAmount = Math.max(0.2, baseRipple + secondaryRipple);
			}

			// target height calculation
			const audioLevel = isDebug ? 1.0 : currentLevel.current;
			const maxHeight = height * 0.8;
			return minBarHeight + (audioLevel * range.strength * rippleAmount * globalPositionFactor * rangePositionFactor * maxHeight);
		}

		function drawBar(index: number, barHeight: number) {
			const x = index * (barWidth + gap);
			const radius = Math.min(barWidth / 2, 1.5);

			ctx.fillStyle = color;
			ctx.beginPath();
			ctx.roundRect(
				x,
				centerY - barHeight / 2,
				barWidth,
				barHeight,
				[radius, radius, radius, radius]
			);
			ctx.fill();
		}

		function draw() {
			ctx.clearRect(0, 0, width, height);

			barStates.current.forEach((bar, i) => {
				drawBar(i, bar.height);
			});
		}

		function drawLoadingMode(time: number) {
			ctx.clearRect(0, 0, width, height);

			// wave parameters
			const waveSpeed = 0.003; // speed of wave travel
			const waveLength = bars * 0.4; // length of one complete wave cycle
			const waveHeight = height * 0.6; // maximum wave height

			barStates.current.forEach((_, i) => {
				// calculate wave position (right to left)
				const normalizedPosition = (bars - 1 - i) / (bars - 1); // flip for right-to-left
				const wavePhase = (time * waveSpeed + normalizedPosition * 2 * Math.PI) % (2 * Math.PI);
				
				// circular wave motion
				const waveAmount = (Math.sin(wavePhase) + 1) / 2; // 0 to 1
				
				// global center bias
				const centerIndex = (bars - 1) / 2;
				const distanceFromCenter = Math.abs(i - centerIndex);
				const maxDistance = centerIndex;
				const centerBias = Math.cos((distanceFromCenter / maxDistance) * (Math.PI / 2));
				
				// combine wave with center bias
				const finalHeight = minBarHeight + (waveAmount * centerBias * waveHeight);
				
				drawBar(i, finalHeight);
			});
		}

		function drawDebugMode() {
			ctx.clearRect(0, 0, width, height);

			// set debug ranges as active
			activeRanges.current = debugBars;

			// render each bar at calculated height
			barStates.current.forEach((_, i) => {
				const range = debugBars.find((r) => i >= r.start && i < r.end);
				const barHeight = calculateBarHeight(i, range, 0, true); // isDebug = true
				drawBar(i, barHeight);
			});
		}

		function update(time: number) {
			frameCount++;

			if (loading) {
				// loading mode: animated wave
				drawLoadingMode(time);
				raf.current = requestAnimationFrame(update);
				return;
			}

			if (debug) {
				// debug mode: render static image once
				if (frameCount === 1) {
					drawDebugMode();
				}
				return; // no animation in debug mode
			}

			// randomly activate/deactivate bar ranges
			activateRandomRanges(time);

			// update physics for all bars
			barStates.current.forEach((bar, i) => {
				updateBarPhysics(bar, i, time);
			});

			draw();
			raf.current = requestAnimationFrame(update);
		}

		raf.current = requestAnimationFrame(update);

		return () => {
			if (raf.current) {
				cancelAnimationFrame(raf.current);
			}
			if (canvas && containerRef.current?.contains(canvas)) {
				canvas.remove();
			}
		};
	}, [bars, width, height, color, debug, loading]);

	return <div ref={containerRef} className="flex justify-center" />;
}
