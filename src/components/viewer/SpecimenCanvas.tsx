import { Html, OrbitControls } from "@react-three/drei";
import { Canvas, useThree } from "@react-three/fiber";
import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import { DRACOLoader } from "three/examples/jsm/loaders/DRACOLoader.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { OBJLoader } from "three/examples/jsm/loaders/OBJLoader.js";
import { STLLoader } from "three/examples/jsm/loaders/STLLoader.js";
import { VIEW_OFFSETS, cameraBus } from "../../engine/cameraBus";
import { geometryToStl, paintNearest, sampleLocalPoints } from "../../engine/meshio";
import type { RenderMode } from "../../types";

export type ViewMesh = {
  key: string;
  url: string;
  format: string;
  scaleMm: number;
  color: string;
  opacity: number;
  mode: RenderMode;
  visible: boolean;
  matrix: number[] | null;
  roughness: number;
  metalness: number;
};

export type ViewerHandle = {
  sample: (key: string, maxPoints: number) => number[][];
  exportStl: (key: string) => Uint8Array | null;
  snapshot: () => string | null;
  paint: (key: string, target: number[][]) => { mean: number; max: number; count: number } | null;
};

type Props = {
  meshes: ViewMesh[];
  landmarks?: { id: string; name: string; position: [number, number, number] }[];
  showLandmarks?: boolean;
  showLabels?: boolean;
  background: string;
  exposure: number;
  lighting: "studio" | "raking" | "neutral";
  dpr: number;
  view: string;
  syncId?: string;
  sync?: boolean;
  clipping?: { axis: "x" | "y" | "z"; offset: number } | null;
  onPick?: (point: [number, number, number], key: string) => void;
  picking?: boolean;
};

export const SpecimenCanvas = forwardRef<ViewerHandle, Props>(function SpecimenCanvas(props, ref) {
  const groups = useRef(new Map<string, THREE.Group>());
  const glRef = useRef<THREE.WebGLRenderer | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.Camera | null>(null);
  useImperativeHandle(ref, () => ({
    sample: (key, maxPoints) => {
      const group = groups.current.get(key);
      return group ? sampleLocalPoints(group, maxPoints) : [];
    },
    exportStl: (key) => {
      const group = groups.current.get(key);
      return group ? geometryToStl(group) : null;
    },
    snapshot: () => {
      if (!glRef.current || !sceneRef.current || !cameraRef.current) return null;
      glRef.current.render(sceneRef.current, cameraRef.current);
      return glRef.current.domElement.toDataURL("image/png");
    },
    paint: (key, target) => {
      const group = groups.current.get(key);
      return group ? paintNearest(group, target) : null;
    },
  }));
  return (
    <Canvas
      className="h-full w-full"
      dpr={props.dpr}
      gl={{ antialias: props.dpr < 2, localClippingEnabled: true, preserveDrawingBuffer: true }}
      camera={{ position: [0, 0, 280], fov: 35, near: 0.1, far: 20000 }}
      onCreated={({ gl, scene, camera }) => {
        glRef.current = gl;
        sceneRef.current = scene;
        cameraRef.current = camera;
        gl.toneMapping = THREE.ACESFilmicToneMapping;
      }}
    >
      <color attach="background" args={[props.background]} />
      <Exposure value={props.exposure} />
      <Lights preset={props.lighting} />
      {props.meshes.filter((mesh) => mesh.visible).map((mesh) => (
        <LoadedMesh
          key={mesh.key}
          mesh={mesh}
          groups={groups.current}
          clipping={props.clipping ?? null}
          picking={props.picking ?? false}
          onPick={props.onPick}
        />
      ))}
      {props.showLandmarks
        ? props.landmarks?.map((landmark) => (
            <group key={landmark.id} position={landmark.position}>
              <mesh raycast={() => null}>
                <sphereGeometry args={[1.6, 16, 12]} />
                <meshBasicMaterial color="#d1a07a" />
              </mesh>
              {props.showLabels ? (
                <Html position={[0, 5, 0]} distanceFactor={140} style={{ pointerEvents: "none", color: "#e7e4de", fontSize: "11px", whiteSpace: "nowrap" }}>
                  {landmark.name}
                </Html>
              ) : null}
            </group>
          ))
        : null}
      <Rig view={props.view} syncId={props.syncId} sync={props.sync ?? false} />
    </Canvas>
  );
});

function Exposure({ value }: { value: number }) {
  const gl = useThree((state) => state.gl);
  useEffect(() => {
    gl.toneMappingExposure = value;
  }, [gl, value]);
  return null;
}

function Lights({ preset }: { preset: "studio" | "raking" | "neutral" }) {
  const key = preset === "raking" ? 2.4 : preset === "neutral" ? 1.1 : 1.7;
  const fill = preset === "raking" ? 0.15 : 0.45;
  return (
    <>
      <ambientLight intensity={preset === "raking" ? 0.18 : 0.38} />
      <hemisphereLight args={["#d9d3c7", "#2a241c", 0.35]} />
      <directionalLight position={preset === "raking" ? [8, 1.2, 2] : [4, 7, 6]} intensity={key} />
      <directionalLight position={[-6, 2, 3]} intensity={fill} />
      <directionalLight position={[0, 4, -7]} intensity={0.55} />
    </>
  );
}

function Rig({ view, syncId, sync }: { view: string; syncId?: string; sync: boolean }) {
  const { camera, controls, invalidate } = useThree();
  const target = useRef(new THREE.Vector3());
  const applying = useRef(false);
  useEffect(() => {
    const offset = VIEW_OFFSETS[view] ?? VIEW_OFFSETS.oblique;
    const direction = new THREE.Vector3(...offset).normalize();
    const radius = Math.max(camera.position.distanceTo(target.current), 180);
    camera.position.copy(target.current.clone().add(direction.multiplyScalar(radius)));
    const orbit = controls as { target?: THREE.Vector3; update?: () => void } | null;
    orbit?.target?.copy(target.current);
    orbit?.update?.();
    invalidate();
  }, [view, camera, controls, invalidate]);
  useEffect(() => {
    if (!sync || !syncId) return;
    return cameraBus.subscribe((origin, shot) => {
      if (origin === syncId) return;
      applying.current = true;
      const orbit = controls as { target?: THREE.Vector3; update?: () => void } | null;
      const center = orbit?.target ?? target.current;
      camera.position.set(center.x + shot.ox, center.y + shot.oy, center.z + shot.oz);
      orbit?.update?.();
      applying.current = false;
    });
  }, [sync, syncId, camera, controls]);
  return (
    <OrbitControls
      makeDefault
      enableDamping
      onChange={() => {
        if (!sync || !syncId || applying.current) return;
        const orbit = controls as { target?: THREE.Vector3 } | null;
        const center = orbit?.target ?? target.current;
        cameraBus.publish(syncId, {
          ox: camera.position.x - center.x,
          oy: camera.position.y - center.y,
          oz: camera.position.z - center.z,
        });
      }}
    />
  );
}

function LoadedMesh({
  mesh,
  groups,
  clipping,
  picking,
  onPick,
}: {
  mesh: ViewMesh;
  groups: Map<string, THREE.Group>;
  clipping: { axis: "x" | "y" | "z"; offset: number } | null;
  picking: boolean;
  onPick?: (point: [number, number, number], key: string) => void;
}) {
  const [object, setObject] = useState<THREE.Object3D | null>(null);
  const [error, setError] = useState<string | null>(null);
  const holder = useRef<THREE.Group>(null);
  useEffect(() => {
    const group = holder.current;
    if (!group) return;
    groups.set(mesh.key, group);
    return () => {
      groups.delete(mesh.key);
    };
  }, [groups, mesh.key, object]);
  useEffect(() => {
    let alive = true;
    setError(null);
    setObject(null);
    const fail = (err: unknown) => {
      if (alive) setError(err instanceof Error ? err.message : "The mesh could not be loaded.");
    };
    if (mesh.format === "glb" || mesh.format === "gltf") {
      const draco = new DRACOLoader();
      draco.setDecoderPath("/draco/");
      const loader = new GLTFLoader();
      loader.setDRACOLoader(draco);
      loader.load(mesh.url, (gltf) => {
        draco.dispose();
        if (alive) setObject(gltf.scene);
      }, undefined, (err) => {
        draco.dispose();
        fail(err);
      });
    } else if (mesh.format === "stl") {
      new STLLoader().load(mesh.url, (geometry) => {
        geometry.computeVertexNormals();
        if (alive) setObject(new THREE.Mesh(geometry));
      }, undefined, fail);
    } else if (mesh.format === "obj") {
      new OBJLoader().load(mesh.url, (group) => {
        group.traverse((child) => {
          const item = child as THREE.Mesh;
          if (item.isMesh) item.geometry.computeVertexNormals();
        });
        if (alive) setObject(group);
      }, undefined, fail);
    } else if (mesh.format === "drc") {
      const draco = new DRACOLoader();
      draco.setDecoderPath("/draco/");
      draco.load(mesh.url, (geometry) => {
        geometry.computeVertexNormals();
        draco.dispose();
        if (alive) setObject(new THREE.Mesh(geometry));
      }, undefined, (err) => {
        draco.dispose();
        fail(err);
      });
    } else {
      setError(`Unsupported viewer format ${mesh.format}.`);
    }
    return () => {
      alive = false;
    };
  }, [mesh.url, mesh.format]);
  const planes = useMemo(() => {
    if (!clipping || mesh.mode !== "section") return [];
    const normal = new THREE.Vector3(clipping.axis === "x" ? 1 : 0, clipping.axis === "y" ? 1 : 0, clipping.axis === "z" ? 1 : 0);
    return [new THREE.Plane(normal, clipping.offset)];
  }, [clipping, mesh.mode]);
  useEffect(() => {
    if (!object) return;
    object.traverse((child) => {
      const item = child as THREE.Mesh;
      if (!item.isMesh) return;
      const generated = item.userData.generated as THREE.Material | undefined;
      if (generated && generated !== item.userData.original) generated.dispose();
      if (!item.userData.original) item.userData.original = item.material;
      const material = materialFor(mesh, item, planes);
      item.userData.generated = material;
      item.material = material;
    });
  }, [object, mesh, planes]);
  const matrix = useMemo(() => {
    const value = new THREE.Matrix4();
    if (mesh.matrix && mesh.matrix.length === 16) value.fromArray(mesh.matrix);
    return value;
  }, [mesh.matrix]);
  if (error) {
    return (
      <Html center>
        <p className="max-w-sm bg-canvas px-2 py-1 text-danger">{error}</p>
      </Html>
    );
  }
  return (
    <group ref={holder} matrix={matrix} matrixAutoUpdate={false}>
      <group scale={mesh.scaleMm}>
        {object ? (
          <primitive
            object={object}
            onPointerDown={(event: { stopPropagation: () => void; point: THREE.Vector3 }) => {
              if (!picking || !onPick) return;
              event.stopPropagation();
              onPick([event.point.x, event.point.y, event.point.z], mesh.key);
            }}
          />
        ) : null}
      </group>
    </group>
  );
}

function materialFor(mesh: ViewMesh, item: THREE.Mesh, planes: THREE.Plane[]): THREE.Material {
  if (mesh.mode === "original") {
    const original = item.userData.original as THREE.Material;
    original.clippingPlanes = planes;
    return original;
  }
  if (mesh.mode === "normals") return new THREE.MeshNormalMaterial({ clippingPlanes: planes, side: THREE.DoubleSide });
  if (mesh.mode === "wireframe") {
    return new THREE.MeshBasicMaterial({ color: mesh.color, wireframe: true, clippingPlanes: planes });
  }
  const vertex = mesh.mode === "vertex" && Boolean(item.geometry.getAttribute("color"));
  const transparent = mesh.mode === "xray" || mesh.opacity < 0.999;
  return new THREE.MeshStandardMaterial({
    color: mesh.color,
    roughness: mesh.roughness,
    metalness: mesh.metalness,
    vertexColors: vertex,
    transparent,
    opacity: mesh.mode === "xray" ? Math.min(mesh.opacity, 0.35) : mesh.opacity,
    depthWrite: mesh.mode !== "xray",
    side: THREE.DoubleSide,
    clippingPlanes: planes,
  });
}

export function meshStatus(meshes: ViewMesh[], loaded: boolean): string {
  if (meshes.length === 0) return "No mesh is selected.";
  return loaded ? "" : "Loading mesh…";
}
