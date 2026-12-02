export type CameraShot = { ox: number; oy: number; oz: number };

type Listener = (origin: string, shot: CameraShot) => void;

const listeners = new Set<Listener>();

export const cameraBus = {
  publish(origin: string, shot: CameraShot) {
    listeners.forEach((listener) => listener(origin, shot));
  },
  subscribe(listener: Listener) {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },
};

export const VIEW_OFFSETS: Record<string, [number, number, number]> = {
  front: [0, 0, 1],
  rear: [0, 0, -1],
  left: [-1, 0, 0],
  right: [1, 0, 0],
  superior: [0, 1, 0.02],
  inferior: [0, -1, 0.02],
  oblique: [0.7, 0.45, 1],
};
