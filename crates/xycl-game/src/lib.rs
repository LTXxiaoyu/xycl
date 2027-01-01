//! XYCL 原生 Minecraft 26.4 客户端引擎。
//!
//! 协议、加密与网络层全部依据 Minecraft 26.4 公开网络行为独立实现。

pub mod anvil;
pub mod advancements;
pub mod client;
pub mod builtin;
pub mod commands;
pub mod crypto;
pub mod debug;
pub mod dialog;
pub mod drops;
pub mod error;
pub mod framing;
pub mod io;
pub mod items;
pub mod java;
pub mod light;
pub mod local;
pub mod map;
pub mod mobs;
pub mod nbt;
pub mod particles;
pub mod player;
pub mod recipe;
pub mod registry;
pub mod scoreboard;
pub mod serverbound;
pub mod sounds;
pub mod stats;
pub mod tablist;
pub mod trading;
pub mod world;
pub mod worldgen;
pub mod entities;

pub use client::{connect, offline_uuid_bytes, BossBar, GameClient, OpenContainer, RayHit};
pub use scoreboard::{Objective, ScoreEntry, Scoreboard};
pub use tablist::{PlayerListEntry, TabList};
pub use entities::Entity;
pub use nbt::{component_text, read_component};
pub use particles::{Particle, ParticleSystem};
pub use player::{Player, PlayerInput, PlayerMovementEffects, EYE_HEIGHT};
pub use registry::Registries;
pub use sounds::{SoundEvent, StopSound};
