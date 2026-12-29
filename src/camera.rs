use glam::{DVec3, Mat4, Vec3, Vec4};

pub struct Camera {
    /// Posición en el mundo, en doble precisión: el mundo mide cientos de km.
    pub pos: DVec3,
    pub yaw: f32,   // radianes; 0 mira hacia -Z
    pub pitch: f32, // radianes; positivo hacia arriba
    pub fov_y: f32,
    /// Alabeo en radianes; positivo inclina a la derecha.
    pub roll: f32,
}

impl Camera {
    pub fn new(pos: DVec3, yaw: f32, pitch: f32) -> Self {
        Self { pos, yaw, pitch, fov_y: 60f32.to_radians(), roll: 0.0 }
    }

    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, sp, -cy * cp)
    }

    pub fn look_at(&mut self, target: DVec3) {
        let d = (target - self.pos).normalize().as_vec3();
        self.pitch = d.y.asin();
        self.yaw = d.x.atan2(-d.z);
    }

    /// Proyección por la rotación de cámara, sin traslación (render relativo a
    /// cámara). Z invertida con plano lejano infinito.
    pub fn view_proj_relative(&self, aspect: f32) -> Mat4 {
        let f = self.forward();
        let r0 = f.cross(Vec3::Y).normalize();
        let u0 = r0.cross(f);
        let (sr, cr) = self.roll.sin_cos();
        let (r, u) = (r0 * cr - u0 * sr, u0 * cr + r0 * sr);
        // Vista: filas (derecha, arriba, -frente); la cámara mira hacia -Z.
        let view = Mat4::from_cols(
            Vec4::new(r.x, u.x, -f.x, 0.0),
            Vec4::new(r.y, u.y, -f.y, 0.0),
            Vec4::new(r.z, u.z, -f.z, 0.0),
            Vec4::W,
        );
        const NEAR: f32 = 0.12;
        let g = 1.0 / (self.fov_y * 0.5).tan();
        let proj = Mat4::from_cols(
            Vec4::new(g / aspect, 0.0, 0.0, 0.0),
            Vec4::new(0.0, g, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 0.0, -1.0),
            Vec4::new(0.0, 0.0, NEAR, 0.0),
        );
        proj * view
    }
}
