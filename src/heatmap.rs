use std::f32::consts::PI;

use bevy::{color::palettes::css::{BLUE, PURPLE, RED, YELLOW}, prelude::*};

use crate::{game_schedule::GameSchedule, game_state::{DebugState, GameState}, motion::PhysicalTranslation, pitch, player::Player, shared::{PitchConfiguration, PitchEnd}};

pub struct HeatmapPlugin;
impl Plugin for HeatmapPlugin{
	fn build(&self, app: &mut App) {
		app
			.add_systems(OnEnter(GameState::Initialize),init_heatmap)
			.add_systems(Update, debug_heatmap.run_if(in_state(DebugState::On)))
			.add_systems(FixedUpdate, update_heatmaps.in_set(GameSchedule::PostMovement));
	}
}

fn debug_heatmap(
	mut gizmos:Gizmos,
	heatmaps:Res<Heatmaps>,
){

	let mut draw_heatmap = |heatmap:&Heatmap, colour:Color, scale:f32|{
		for y in 0 .. heatmap.vertical{
			for x in 0 .. heatmap.horizontal{
				let cell = IVec2::new(x, y);
				if let Some(heat) = heatmap.get_cell(cell){
					if *heat > 0.1{
						gizmos.rect(
							Isometry3d::new(heatmap.cell_to_world(cell).with_y(1.),Quat::from_rotation_x(PI * 0.5)), 
							Vec2::new(heatmap.tile_width * scale, heatmap.tile_height * scale),
							colour.with_alpha(*heat));
					}
				}

			}
		}
		

	};

	draw_heatmap(&heatmaps.north, RED.into(), 1.0);
	draw_heatmap(&heatmaps.south, BLUE.into(), 0.95);
	//draw_heatmap(&heatmaps.south);
}

fn init_heatmap(
	mut commands:Commands,
	pitch_config:Res<PitchConfiguration>,
){
	let pitch_half = Vec2::new(pitch_config.half_width, pitch_config.half_length);
	let heatmaps = Heatmaps{
		north: Heatmap::new(pitch_config.heatmap_width, pitch_config.heatmap_length, pitch_half),
		south: Heatmap::new(pitch_config.heatmap_width, pitch_config.heatmap_length, pitch_half),
	};
	commands.insert_resource(heatmaps);
}

fn update_heatmaps(
	mut heatmaps:ResMut<Heatmaps>,
	players:Query<(&PhysicalTranslation, &PitchEnd), With<Player>>,
){
	heatmaps.north.reset();
	heatmaps.south.reset();
	for (translation, end) in players{
		match end{
			PitchEnd::North => heatmaps.north.add_player(translation.0),
			PitchEnd::South => heatmaps.south.add_player(translation.0),
		}
	}
}

#[derive(Resource)]
pub struct Heatmaps{
	pub north:Heatmap,
	pub south:Heatmap,
}

pub struct Heatmap{
	vertical:i32,
	horizontal:i32,
	pitch_half:Vec2,
	tile_width:f32,
	tile_height:f32,
	cells:Vec<f32>,
	half_tile:Vec3,
}

impl Heatmap{
	pub fn new(horizontal:usize, vertical:usize, pitch_half:Vec2 )->Self{
		let tile_width = (pitch_half.x * 2.) / horizontal as f32;
		let tile_height = (pitch_half.y * 2.) / vertical as f32;
		Self{ 
			vertical:vertical as i32,
			horizontal: horizontal as i32, 
			cells: vec![0.;vertical * horizontal],
			pitch_half,
			tile_width, 
			tile_height, 
			half_tile:Vec3::new(tile_width * 0.5, 0., tile_height * 0.5),
		}
	}

	pub fn world_to_cell(&self, coord:Vec3)->IVec2 {
		IVec2::new(
			((coord.x + self.pitch_half.x) / self.tile_width).floor() as i32, 
			((coord.z + self.pitch_half.y) / self.tile_height).floor() as i32,
		)
	}
	
	fn idx_to_cell(&self, idx:usize)->IVec2{
		IVec2::new(idx as i32 % self.horizontal, idx as i32 / self.horizontal)
	}

	fn cell_to_world(&self, cell:IVec2)->Vec3{	
		Vec3::new(
			(cell.x as f32 * self.tile_width) - self.pitch_half.x, 
			0., 
			(cell.y as f32 * self.tile_height) - self.pitch_half.y)
		 	+ self.half_tile
	}

	fn cell_to_idx(&self, cell:IVec2)->Option<usize>{
		if cell.y < 0 || cell.x <0 || cell.y >= self.vertical || cell.x >= self.horizontal{
			None
		} 
		else{
			Some(((cell.y * self.horizontal) + cell.x) as usize)
		}
	}

	pub fn get_cell_mut(&mut self, cell_coord:IVec2)->Option<&mut f32>{
		self.cell_to_idx(cell_coord).and_then(|idx| self.cells.get_mut(idx) ).or(None)
	}

	pub fn get_cell(&self, cell_coord:IVec2)->Option<&f32>{
		self.cell_to_idx(cell_coord).and_then(|idx| self.cells.get(idx) ).or(None)
	}

	pub fn add_player(&mut self, coord:Vec3){
		let cell_coord = self.world_to_cell(coord);
		let cell_position = Vec2::new(
			(((coord.x + self.pitch_half.x).rem_euclid(self.tile_width)) / self.tile_width) - 0.5, 
			(((coord.z + self.pitch_half.y).rem_euclid(self.tile_height)) / self.tile_height) - 0.5);

		let weight_x = cell_position.x.abs();
		let weight_y = cell_position.y.abs();

		if let Some(cell) = self.get_cell_mut(cell_coord) {
			*cell += (1.0 - weight_x) * (1.0 - weight_y);
		}
		if let Some(cell) = self.get_cell_mut(cell_coord.with_x(cell_coord.x + cell_position.x.signum() as i32)) {
			*cell += weight_x * (1.0 - weight_y);
		}
		if let Some(cell) = self.get_cell_mut(cell_coord.with_y(cell_coord.y + cell_position.y.signum() as i32)) {
			*cell += (1.0 - weight_x) * weight_y;
		}
		if let Some(cell) = self.get_cell_mut(cell_coord
			.with_y(cell_coord.y + cell_position.y.signum() as i32)
			.with_x(cell_coord.x + cell_position.x.signum() as i32)) {
			*cell += weight_x * weight_y;
		}
	}

	pub fn reset(&mut self){
		self.cells.fill(0.);
	}

}