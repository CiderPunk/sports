use bevy::prelude::*;

use crate::assets::AssetLoadState;

pub struct GameStatePlugin;

impl Plugin for GameStatePlugin{
	fn build(&self, app: &mut App) {
		app
			.init_state::<GameState>()
			.init_state::<DebugState>()
			.add_systems(OnEnter(AssetLoadState::Loaded), |mut next_state: ResMut<NextState<GameState>>| {
				info!("Game Initializing");
				next_state.set(GameState::Initialize); 
			})
			.add_systems(OnEnter(GameState::Initialize), |mut next_state: ResMut<NextState<GameState>>| { 
				info!("Game Starting");
				next_state.set(GameState::Playing );
			})
		.add_systems(OnEnter(GameState::Initialize), init_debug);
	}
}

fn init_debug(
	mut next_state:ResMut<NextState<DebugState>>
){
	next_state.set(DebugState::On);
}

#[derive(States, Debug, Clone, PartialEq, Eq, Hash, Default, Copy)]
pub enum DebugState{
	#[default]
	Off,
	On,
}


#[derive(States, Debug, Clone, PartialEq, Eq, Hash, Default, Copy)]
pub enum GameState {
  #[default]
  Loading,
  Initialize,
  Playing,
}

