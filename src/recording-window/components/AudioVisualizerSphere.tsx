import { useEffect, useRef } from 'react';
import * as THREE from 'three';
import { useAudioLevel } from '../../state';

type Props = {
  size?: number; // canvas width and height in px
  color?: number | string; // sphere and emissive color
};

export function AudioVisualizerSphere({ size = 200, color = '#4ade80' }: Props) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const meshRef = useRef<THREE.Mesh>();
  const materialRef = useRef<THREE.MeshStandardMaterial>();
  const levelRef = useRef(0);
  const frameIdRef = useRef<number>();
  const rendererRef = useRef<THREE.WebGLRenderer>();

  useAudioLevel((lvl: number) => {
    levelRef.current = lvl / 100;
  });

  useEffect(() => {
    if (!containerRef.current) return;

    // scene and camera setup
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(50, 1, 0.1, 1000);
    camera.position.z = 3;

    // sphere geometry and material
    const geometry = new THREE.SphereGeometry(1, 32, 32);
    const material = new THREE.MeshStandardMaterial({ color, emissive: color, emissiveIntensity: 0 });
    const sphere = new THREE.Mesh(geometry, material);
    meshRef.current = sphere;
    materialRef.current = material;
    scene.add(sphere);

    // lighting
    const ambient = new THREE.AmbientLight(0xffffff, 0.5);
    scene.add(ambient);
    const point = new THREE.PointLight(0xffffff, 1);
    point.position.set(5, 5, 5);
    scene.add(point);

    // renderer
    const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    renderer.setSize(size, size);
    renderer.setPixelRatio(window.devicePixelRatio);
    rendererRef.current = renderer;
    containerRef.current.appendChild(renderer.domElement);

    // animation loop
    const animate = () => {
      const level = levelRef.current;
      const scale = 1 + level * 0.5;
      sphere.scale.set(scale, scale, scale);
      material.emissiveIntensity = level;
      renderer.render(scene, camera);
      frameIdRef.current = requestAnimationFrame(animate);
    };
    frameIdRef.current = requestAnimationFrame(animate);

    // cleanup
    return () => {
      if (frameIdRef.current) cancelAnimationFrame(frameIdRef.current);
      renderer.dispose();
      geometry.dispose();
      material.dispose();
      containerRef.current?.removeChild(renderer.domElement);
    };
  }, [size, color]);

  return <div ref={containerRef} className="flex justify-center" style={{ width: size, height: size }} />;
}
