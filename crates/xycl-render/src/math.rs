//! Minimal column-major matrix math for the wgpu renderer (wgpu clip space, z in 0..1).

pub type Mat4 = [f32; 16];

pub fn mat_mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + r] * b[c * 4 + k];
            }
            out[c * 4 + r] = s;
        }
    }
    out
}

pub fn perspective_rh(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fov_y / 2.0).tan();
    [
        f / aspect, 0.0, 0.0, 0.0,
        0.0, f, 0.0, 0.0,
        0.0, 0.0, far / (near - far), -1.0,
        0.0, 0.0, near * far / (near - far), 0.0,
    ]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    if l > 1e-8 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 1.0] }
}

pub fn look_at_rh(eye: [f32; 3], center: [f32; 3], up: [f32; 3]) -> Mat4 {
    let f = normalize([center[0] - eye[0], center[1] - eye[1], center[2] - eye[2]]);
    let s = normalize(cross(f, up));
    let u = cross(s, f);
    [
        s[0], u[0], -f[0], 0.0,
        s[1], u[1], -f[1], 0.0,
        s[2], u[2], -f[2], 0.0,
        -dot(s, eye), -dot(u, eye), dot(f, eye), 1.0,
    ]
}

/// First-person camera using Minecraft's yaw/pitch convention (degrees; yaw 0 looks +Z, pitch positive looks down).
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub fov_y_deg: f32,
    pub aspect: f32,
}

impl Camera {
    pub fn look_dir(&self) -> [f32; 3] {
        let yaw = self.yaw_deg.to_radians();
        let pitch = self.pitch_deg.to_radians();
        [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
    }

    pub fn view_proj(&self) -> Mat4 {
        let f = self.look_dir();
        let center = [self.eye[0] + f[0], self.eye[1] + f[1], self.eye[2] + f[2]];
        let view = look_at_rh(self.eye, center, [0.0, 1.0, 0.0]);
        let proj = perspective_rh(self.fov_y_deg.to_radians(), self.aspect.max(0.01), 0.05, 1024.0);
        mat_mul(&proj, &view)
    }
}

/// Six clip-space frustum planes (left, right, bottom, top, near, far) extracted from a
/// column-major view-projection matrix (wgpu clip space: z in 0..1).
pub fn frustum_planes(vp: &Mat4) -> [[f32; 4]; 6] {
    let row = |r: usize| [vp[r], vp[4 + r], vp[8 + r], vp[12 + r]];
    let (r0, r1, r2, r3) = (row(0), row(1), row(2), row(3));
    let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
    let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
    [add(r3, r0), sub(r3, r0), add(r3, r1), sub(r3, r1), r2, sub(r3, r2)]
}

/// Conservative AABB test: false only when the box is fully outside one frustum plane.
pub fn aabb_in_frustum(planes: &[[f32; 4]; 6], min: [f32; 3], max: [f32; 3]) -> bool {
    for p in planes {
        let px = if p[0] >= 0.0 { max[0] } else { min[0] };
        let py = if p[1] >= 0.0 { max[1] } else { min[1] };
        let pz = if p[2] >= 0.0 { max[2] } else { min[2] };
        if p[0] * px + p[1] * py + p[2] * pz + p[3] < 0.0 {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frustum_keeps_box_in_front_and_drops_box_behind_camera() {
        let cam = Camera { eye: [0.0, 80.0, 0.0], yaw_deg: 0.0, pitch_deg: 0.0, fov_y_deg: 90.0, aspect: 16.0 / 9.0 };
        let planes = frustum_planes(&cam.view_proj());
        assert!(aabb_in_frustum(&planes, [-8.0, 60.0, 16.0], [8.0, 100.0, 32.0]));
        assert!(!aabb_in_frustum(&planes, [-8.0, 60.0, -32.0], [8.0, 100.0, -16.0]));
        assert!(!aabb_in_frustum(&planes, [200.0, 60.0, 16.0], [216.0, 100.0, 32.0]));
    }
}