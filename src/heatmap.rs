use bevy::prelude::*;

use crate::{game_schedule::GameSchedule, game_state::GameState, motion::PhysicalTranslation, pitch, player::Player, shared::{PitchConfiguration, PitchEnd}};

pub struct HeatmapPlugin;
impl Plugin for HeatmapPlugin{
	fn build(&self, app: &mut App) {
		app
			.add_systems(OnEnter(GameState::Initialize),init_heatmap)
			.add_systems(FixedUpdate, update_heatmaps.in_set(GameSchedule::PostMovement));
	}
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
}

impl Heatmap{
	pub fn new(horizontal:usize, vertical:usize, pitch_half:Vec2 )->Self{
		Self{ 
			vertical:vertical as i32,
			horizontal: horizontal as i32, 
			cells: vec![0.;vertical * horizontal],
			pitch_half,
			tile_width: (pitch_half.x * 2.) / horizontal as f32, 
			tile_height:(pitch_half.y * 2.) / vertical as f32, 
		}
	}

	pub fn world_to_cell(&self, coord:Vec3)->IVec2 {
		IVec2::new(
			((coord.x + self.pitch_half.x) / self.tile_width).floor() as i32, 
			((coord.z + self.pitch_half.y) / self.tile_height).floor() as i32,
		)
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
			((coord.x.rem_euclid(self.tile_width + self.pitch_half.x)) / self.tile_width) - 0.5, 
			((coord.z.rem_euclid(self.tile_height + self.pitch_half.y)) / self.tile_height) - 0.5);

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