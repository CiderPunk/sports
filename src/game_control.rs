use bevy::{prelude::*, time::Stopwatch};
use bevy_enhanced_input::prelude::*;

use crate::{game_state::{DebugState, GameState}, team::PlayerControlled};

pub struct GameControlPlugin;

impl Plugin for GameControlPlugin{
	fn build(&self, app: &mut App) {
		app
			.add_input_context::<GameControl>()
			.add_systems(OnEnter(GameState::Initialize), spawn_controls)
			.add_observer(direction_input_started)			
			.add_observer(direction_input_stopped)
			.add_observer(kick_started)			
			.add_observer(kick_finished)
			.add_observer(toggle_debug)
			;
	}
}

#[derive(InputAction)]
#[action_output(Vec2)]
struct MovementInput;

#[derive(InputAction)]
#[action_output(bool)]
struct Kick;


#[derive(InputAction)]
#[action_output(bool)]
struct DebugToggle;


#[derive(Component, Clone)]
#[relationship(relationship_target = TeamInputControllers)]
pub struct TeamInputController(pub Entity);

#[derive(Component)]
#[relationship_target(relationship = TeamInputController)]
pub struct TeamInputControllers(Vec<Entity>);


#[derive(Component, Default, Clone, Copy)]
pub struct GameControl;



#[derive(Component)]
pub struct ActiveControl{
	pub team:Entity,
}



#[derive(Component, Debug, Default)]
pub struct MovementControl{
	pub direction:Vec2,
	pub kick:bool,
	pub kick_timer:Stopwatch,
}

fn direction_input_stopped(
	event:On<Complete<MovementInput>>,
	context:Query<&TeamInputController>,
	query:Query<(&mut MovementControl, &ActiveControl)>,
){
	if let Ok(team) = context.get(event.context){
		for (mut movement, active_control) in query{
			if active_control.team == team.0{
				movement.direction = Vec2::ZERO;
			}
		}
	}
}

fn direction_input_started(
	event:On<Fire<MovementInput>>,
	context:Query<&TeamInputController>,
	query:Query<(&mut MovementControl, &ActiveControl)>,
){
	if let Ok(team) = context.get(event.context){
		for (mut movement, active_control) in query{
			if active_control.team == team.0{
				movement.direction = Vec2::new(event.value.x, -event.value.y);
			}
		}
	}
}

fn toggle_debug(
	_:On<Start<DebugToggle>>,
	current_state:Res<State<DebugState>>,
	mut next_state:ResMut<NextState<DebugState>>,
){
	let new_state = match current_state.get() {
			DebugState::Off => DebugState::On,
			DebugState::On => DebugState::Off,
	};
	next_state.set(new_state);

}

fn kick_started(
	event:On<Fire<Kick>>,
	context:Query<&TeamInputController>,
	query:Query<(&mut MovementControl, &ActiveControl)>,
){
	if let Ok(team) = context.get(event.context){
		for (mut movement, active_control) in query{
			if active_control.team == team.0{
				movement.kick = true;
			}
		}
	}
}

fn kick_finished(
	event:On<Complete<Kick>>,
	context:Query<&TeamInputController>,
	query:Query<(&mut MovementControl, &ActiveControl)>,
){
	if let Ok(team) = context.get(event.context){
		for (mut movement, active_control) in query{
			if team.0 == active_control.team{
				movement.kick = false;
			}
		}
	}
}



//test
fn spawn_controls(
	teams:Query<Entity, With<PlayerControlled>>,
	mut commands:Commands,

){
	let Some(team_entity) = teams.iter().next() else{
		panic!("No teams found to control");
	};

	info!("GameControl spawned");

	let control_entity = commands.spawn_scene(bsn!{
		GameControl
		Actions<GameControl>[
			Action::<MovementInput>::new()
			DeadZone::default()
			Bindings[
				{preset::cardinal::wasd_keys()}
				-- 
				{preset::cardinal::dpad()}
				--
				{preset::axial::left_stick()}				
			]
			-- 
			Action::<Kick>::new()
			Bindings[ 
				Binding(KeyCode::Space)
				--
				Binding(GamepadButton::South)
			]
			--
			Action::<DebugToggle>::new()
			Bindings[
				Binding(KeyCode::F3)
			]
		]
	}).id();
	commands.entity(control_entity).insert(TeamInputController(team_entity));
}