import { Html, OrbitControls } from "@react-three/drei";
import { Canvas, useThree } from "@react-three/fiber";
import { forwardRef, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import { DRACOLoader } from "three/examples/jsm/loaders/DRACOLoader.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { OBJLoader } from "three/examples/jsm/loaders/OBJLoader.js";
import { STLLoader } from "three/examples/jsm/loaders/STLLoader.js";
import { VIEW_OFFSETS, cameraBus } from "../../engine/cameraBus";
import {
  boundsOf,
  decimateToStl,
  disposeObject3D,
  geometryToStl,
  paintNearest,
  sampleLocalPoints,
  samplePointsWithNormals,
  sampleWorldPoints,
} from "../../engine/meshio";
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
  sampleWorld: (key: string, maxPoints: number) => number[][];
  sampleWithNormals: (
    key: string,
    maxPoints: number,
    useWorld?: boolean,
  ) => { points: number[][]; normals: number[][] | null };
  exportStl: (key: string) => Uint8Array | null;
  decimateStl: (key: string, cellSize: number) => { bytes: Uint8Array; vertices: number; faces: number } | null;
  bounds: (key: string) => { min: [number, number, number]; max: [number, number, number] } | null;
  snapshot: () => string | null;
  paint: (key: string, target: number[][], useWorld?: boolean) => { mean: number; max: number; count: number } | null;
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
  viewSeq?: number;
  syncId?: string;
  sync?: boolean;
  clipping?: { axis: "x" | "y" | "z"; offset: number } | null;
  onPick?: (point: [number, number, number], key: string) => void;
  onMeshLoaded?: (key: string, bounds: { min: [number, number, number]; max: [number, number, number] } | null) => void;
  picking?: boolean;
};

export const SpecimenCanvas = forwardRef<ViewerHandle, Props>(function SpecimenCanvas(props, ref) {
  const groups = useRef(new Map<string, THREE.Group>());
  const glRef = useRef<THREE.WebGLRenderer | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.Camera | null>(null);
  const invalidateRef = useRef<(() => void) | null>(null);
  const [fitVersion, setFitVersion] = useState(0);

  const landmarkGeometry = useMemo(() => new THREE.SphereGeometry(1.6, 16, 12), []);
  const landmarkMaterial = useMemo(() => new THREE.MeshBasicMaterial({ color: "#d1a07a" }), []);
  useEffect(() => {
    return () => {
      landmarkGeometry.dispose();
      landmarkMaterial.dispose();
    };
  }, [landmarkGeometry, landmarkMaterial]);

  useImperativeHandle(ref, () => ({
    sample: (key, maxPoints) => {
      const group = groups.current.get(key);
      return group ? sampleLocalPoints(group, maxPoints) : [];
    },
    sampleWorld: (key, maxPoints) => {
      const group = groups.current.get(key);
      return group ? sampleWorldPoints(group, maxPoints) : [];
    },
    sampleWithNormals: (key, maxPoints, useWorld = false) => {
      const group = groups.current.get(key);
      return group ? samplePointsWithNormals(group, maxPoints, useWorld) : { points: [], normals: null };
    },
    exportStl: (key) => {
      const group = groups.current.get(key);
      return group ? geometryToStl(group) : null;
    },
    decimateStl: (key, cellSize) => {
      const group = groups.current.get(key);
      return group ? decimateToStl(group, cellSize) : null;
    },
    bounds: (key) => {
      const group = groups.current.get(key);
      return group ? boundsOf(group) : null;
    },
    snapshot: () => {
      if (!glRef.current || !sceneRef.current || !cameraRef.current) return null;
      glRef.current.render(sceneRef.current, cameraRef.current);
      return glRef.current.domElement.toDataURL("image/png");
    },
    paint: (key, target, useWorld = false) => {
      const group = groups.current.get(key);
      const result = group ? paintNearest(group, target, useWorld) : null;
      invalidateRef.current?.();
      return result;
    },
  }));

  const meshKeySignature = props.meshes.map((mesh) => `${mesh.key}:${mesh.url}`).join("|");

  return (
    <Canvas
      className="h-full w-full"
      frameloop="demand"
      dpr={props.dpr}
      gl={{ antialias: props.dpr < 2, localClippingEnabled: true, preserveDrawingBuffer: true }}
      camera={{ position: [0, 0, 280], fov: 35, near: 0.1, far: 20000 }}
      onCreated={({ gl, scene, camera, invalidate }) => {
        glRef.current = gl;
        sceneRef.current = scene;
        cameraRef.current = camera;
        invalidateRef.current = invalidate;
        gl.toneMapping = THREE.ACESFilmicToneMapping;
      }}
    >
      <color attach="background" args={[props.background]} />
      <Exposure value={props.exposure} />
      <Lights preset={props.lighting} />
      {props.meshes
        .filter((mesh) => mesh.visible)
        .map((mesh) => (
          <LoadedMesh
            key={mesh.key}
            mesh={mesh}
            groups={groups.current}
            clipping={props.clipping ?? null}
            picking={props.picking ?? false}
            onPick={props.onPick}
            onLoaded={(bounds) => {
              setFitVersion((v) => v + 1);
              props.onMeshLoaded?.(mesh.key, bounds);
            }}
          />
        ))}
      {props.showLandmarks
        ? props.landmarks?.map((landmark) => (
            <group key={landmark.id} position={landmark.position}>
              <mesh geometry={landmarkGeometry} material={landmarkMaterial} raycast={() => null} />
              {props.showLabels ? (
                <Html
                  position={[0, 5, 0]}
                  distanceFactor={140}
                  style={{ pointerEvents: "none", color: "#e7e4de", fontSize: "11px", whiteSpace: "nowrap" }}
                >
                  {landmark.name}
                </Html>
              ) : null}
            </group>
          ))
        : null}
      <Rig
        view={props.view}
        viewSeq={props.viewSeq ?? 0}
        syncId={props.syncId}
        sync={props.sync ?? false}
        groups={groups.current}
        meshKeySignature={meshKeySignature}
        fitVersion={fitVersion}
      />
    </Canvas>
  );
});

function Exposure({ value }: { value: number }) {
  const { gl, invalidate } = useThree();
  useEffect(() => {
    gl.toneMappingExposure = value;
    invalidate();
  }, [gl, value, invalidate]);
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

function computeSceneSphere(groups: Map<string, THREE.Group>): THREE.Sphere | null {
  const box = new THREE.Box3();
  let hasAny = false;
  for (const group of groups.values()) {
    group.updateWorldMatrix(true, true);
    const groupBox = new THREE.Box3().setFromObject(group);
    if (!groupBox.isEmpty()) {
      box.union(groupBox);
      hasAny = true;
    }
  }
  if (!hasAny || box.isEmpty()) return null;
  const sphere = new THREE.Sphere();
  box.getBoundingSphere(sphere);
  return sphere;
}

function Rig({
  view,
  viewSeq,
  syncId,
  sync,
  groups,
  meshKeySignature,
  fitVersion,
}: {
  view: string;
  viewSeq: number;
  syncId?: string;
  sync: boolean;
  groups: Map<string, THREE.Group>;
  meshKeySignature: string;
  fitVersion: number;
}) {
  const { camera, controls, invalidate } = useThree();
  const target = useRef(new THREE.Vector3());
  const applying = useRef(false);
  const lastFittedSig = useRef("");

  useEffect(() => {
    if (!meshKeySignature || lastFittedSig.current === meshKeySignature) return;
    const sphere = computeSceneSphere(groups);
    if (!sphere || sphere.radius <= 0) return;
    lastFittedSig.current = meshKeySignature;
    target.current.copy(sphere.center);
    const offset = VIEW_OFFSETS[view] ?? VIEW_OFFSETS.oblique;
    const direction = new THREE.Vector3(...offset).normalize();
    const fovRad =
      camera instanceof THREE.PerspectiveCamera ? THREE.MathUtils.degToRad(camera.fov) : THREE.MathUtils.degToRad(35);
    const distance = Math.max((sphere.radius / Math.sin(fovRad / 2)) * 1.15, 20);
    if (camera instanceof THREE.PerspectiveCamera) {
      camera.near = Math.max(distance / 2000, 0.01);
      camera.far = Math.max(distance * 50, 20000);
      camera.updateProjectionMatrix();
    }
    camera.position.copy(target.current.clone().add(direction.multiplyScalar(distance)));
    const orbit = controls as { target?: THREE.Vector3; update?: () => void } | null;
    orbit?.target?.copy(target.current);
    orbit?.update?.();
    invalidate();
  }, [meshKeySignature, fitVersion, view, camera, controls, groups, invalidate]);

  useEffect(() => {
    const offset = VIEW_OFFSETS[view] ?? VIEW_OFFSETS.oblique;
    const direction = new THREE.Vector3(...offset).normalize();
    const orbit = controls as { target?: THREE.Vector3; update?: () => void } | null;
    const sphere = computeSceneSphere(groups);
    const center = sphere ? sphere.center : (orbit?.target ?? target.current);
    const fallbackRadius = sphere && sphere.radius > 0 ? Math.max(sphere.radius * 3.1, 20) : 220;
    const currentDist = camera.position.distanceTo(center);
    const radius = currentDist > 1e-3 ? currentDist : fallbackRadius;
    target.current.copy(center);
    camera.position.copy(center.clone().add(direction.multiplyScalar(radius)));
    orbit?.target?.copy(center);
    orbit?.update?.();
    invalidate();
  }, [view, viewSeq, camera, controls, groups, invalidate]);

  useEffect(() => {
    if (!sync || !syncId) return;
    return cameraBus.subscribe((origin, shot) => {
      if (origin === syncId) return;
      applying.current = true;
      const orbit = controls as { target?: THREE.Vector3; update?: () => void } | null;
      const center = orbit?.target ?? target.current;
      camera.position.set(center.x + shot.ox, center.y + shot.oy, center.z + shot.oz);
      orbit?.update?.();
      invalidate();
      applying.current = false;
    });
  }, [sync, syncId, camera, controls, invalidate]);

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
  onLoaded,
}: {
  mesh: ViewMesh;
  groups: Map<string, THREE.Group>;
  clipping: { axis: "x" | "y" | "z"; offset: number } | null;
  picking: boolean;
  onPick?: (point: [number, number, number], key: string) => void;
  onLoaded?: (bounds: { min: [number, number, number]; max: [number, number, number] } | null) => void;
}) {
  const { invalidate } = useThree();
  const [object, setObject] = useState<THREE.Object3D | null>(null);
  const [error, setError] = useState<string | null>(null);
  const holder = useRef<THREE.Group>(null);
  const onLoadedRef = useRef(onLoaded);
  onLoadedRef.current = onLoaded;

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
    let loadedObject: THREE.Object3D | null = null;
    setError(null);
    setObject(null);
    const accept = (obj: THREE.Object3D) => {
      if (!alive) {
        disposeObject3D(obj);
        return;
      }
      loadedObject = obj;
      setObject(obj);
      invalidate();
    };
    const fail = (err: unknown) => {
      if (alive) {
        setError(err instanceof Error ? err.message : "The mesh could not be loaded.");
        invalidate();
      }
    };
    if (!mesh.url) {
      fail(new Error("Mesh asset path is unavailable."));
      return () => {
        alive = false;
      };
    }
    if (mesh.format === "glb" || mesh.format === "gltf") {
      const draco = new DRACOLoader();
      draco.setDecoderPath("/draco/");
      const loader = new GLTFLoader();
      loader.setDRACOLoader(draco);
      loader.load(
        mesh.url,
        (gltf) => {
          draco.dispose();
          accept(gltf.scene);
        },
        undefined,
        (err) => {
          draco.dispose();
          fail(err);
        },
      );
    } else if (mesh.format === "stl") {
      new STLLoader().load(
        mesh.url,
        (geometry) => {
          if (!geometry.getAttribute("normal")) geometry.computeVertexNormals();
          accept(new THREE.Mesh(geometry));
        },
        undefined,
        fail,
      );
    } else if (mesh.format === "obj") {
      new OBJLoader().load(
        mesh.url,
        (group) => {
          group.traverse((child) => {
            const item = child as THREE.Mesh;
            if (item.isMesh && !item.geometry.getAttribute("normal")) {
              item.geometry.computeVertexNormals();
            }
          });
          accept(group);
        },
        undefined,
        fail,
      );
    } else if (mesh.format === "drc") {
      const draco = new DRACOLoader();
      draco.setDecoderPath("/draco/");
      draco.load(
        mesh.url,
        (geometry) => {
          if (!geometry.getAttribute("normal")) geometry.computeVertexNormals();
          draco.dispose();
          accept(new THREE.Mesh(geometry));
        },
        undefined,
        (err) => {
          draco.dispose();
          fail(err);
        },
      );
    } else {
      fail(new Error(`Unsupported viewer format ${mesh.format}.`));
    }
    return () => {
      alive = false;
      if (loadedObject) {
        disposeObject3D(loadedObject);
        loadedObject = null;
      }
    };
  }, [mesh.url, mesh.format, invalidate]);

  useEffect(() => {
    if (!object || !holder.current) return;
    onLoadedRef.current?.(boundsOf(holder.current));
    invalidate();
  }, [object, mesh.scaleMm, invalidate]);

  const planes = useMemo(() => {
    if (!clipping || mesh.mode !== "section") return [];
    const normal = new THREE.Vector3(
      clipping.axis === "x" ? 1 : 0,
      clipping.axis === "y" ? 1 : 0,
      clipping.axis === "z" ? 1 : 0,
    );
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
      item.userData.generated = material === item.userData.original ? undefined : (material as THREE.Material);
      item.material = material;
    });
    invalidate();
  }, [
    object,
    mesh.mode,
    mesh.color,
    mesh.opacity,
    mesh.roughness,
    mesh.metalness,
    planes,
    invalidate,
  ]);

  const matrix = useMemo(() => {
    const value = new THREE.Matrix4();
    if (mesh.matrix && mesh.matrix.length === 16) value.fromArray(mesh.matrix);
    return value;
  }, [mesh.matrix]);

  useEffect(() => {
    if (holder.current) {
      holder.current.matrix.copy(matrix);
      holder.current.matrixWorldNeedsUpdate = true;
      holder.current.updateMatrixWorld(true);
    }
    invalidate();
  }, [matrix, mesh.scaleMm, invalidate]);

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

function materialFor(mesh: ViewMesh, item: THREE.Mesh, planes: THREE.Plane[]): THREE.Material | THREE.Material[] {
  if (mesh.mode === "original") {
    const original = item.userData.original as THREE.Material | THREE.Material[];
    if (Array.isArray(original)) {
      for (const mat of original) {
        mat.clippingPlanes = planes;
        mat.needsUpdate = true;
      }
      return original;
    }
    original.clippingPlanes = planes;
    original.needsUpdate = true;
    return original;
  }
  if (mesh.mode === "normals") {
    return new THREE.MeshNormalMaterial({ clippingPlanes: planes, side: THREE.DoubleSide });
  }
  if (mesh.mode === "wireframe") {
    return new THREE.MeshBasicMaterial({ color: mesh.color, wireframe: true, clippingPlanes: planes });
  }
  const vertex = mesh.mode === "vertex" && Boolean(item.geometry.getAttribute("color"));
  const transparent = mesh.mode === "xray" || mesh.opacity < 0.999;
  return new THREE.MeshStandardMaterial({
    color: vertex ? "#ffffff" : mesh.color,
    roughness: mesh.mode === "solid" ? 0.5 : mesh.roughness,
    metalness: mesh.metalness,
    vertexColors: vertex,
    transparent,
    opacity: mesh.mode === "xray" ? Math.min(mesh.opacity, 0.35) : mesh.opacity,
    depthWrite: mesh.mode !== "xray",
    side: THREE.DoubleSide,
    clippingPlanes: planes,
  });
}
