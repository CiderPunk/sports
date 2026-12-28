use bevy::prelude::*;
use rand::distr::Map;
use std::{f32::consts::PI, time::Duration };
use bevy::{gltf::GltfMesh, light::NotShadowCaster, time::{Stopwatch, common_conditions::on_timer}, world_serialization::WorldInstanceReady};
use bevy_asset_loader::prelude::*;
use crate::{ animation_manager::AnimationManager, assets::AssetLoadState, ball::{self, AfterTouch, BALL_GROUND_LEVEL, Ball, BallAdjustMessage, BallHistory}, constants::*, game_control::{ActiveControl, MovementControl}, game_gizmos::{GameGizmoStore, GizmoColour}, game_schedule::GameSchedule, game_state::GameState, get_gltf_primative, kit::{KitConfiguration, KitGenerator}, match_state::{BallPressure, MatchState, PlayerSnapshot, PossesionMessage}, motion::{ChildPhysicalOffset, PhysicalChildren, PhysicalParent, PhysicalRotation, PhysicalTranslation, Velocity}, physics::{ColliderShape::self, CylinderTarget, EPSILON_TOLERANCE, SphereTarget}, shared::{ColliderType, PitchCollisionZone, PitchEnd, Restitution, SoccerCollider}, team::{ PlayerControlled, Team, TeamMember, TeamMembers}, think_distributor::{ThinkNext, Thinker}};

const PLAYER_SPEED: f32 = 8.;
const PLAYER_SLIDE_SPEED: f32 = 18.;
const PLAYER_SLIDE_RECOVERY_TIME: f32 = 0.8;
const PLAYER_SLIDE_TIME:f32 = 0.6;
const PLAYER_SLIDE_MIN_DISTANCE:f32 = 1.5;
const PLAYER_TURN_SPEED: f32 = 3.0;

const PLAYER_COLLISION_RADIUS:f32 = 0.5;
const PLAYER_RESTITUTION:f32 = 0.6;
const SLIDE_COLLIDER_RADIUS:f32 = 0.75;
const SLIDE_OFFSET_DISTANCE:f32 = 0.4;

pub const PLAYER_HEIGHT:f32 = 1.8;
//maximum button hold time for max power
const MAX_POWER_HOLD:f32 = 0.5;
const KICK_RECOVERY_TIME:f32 = 0.3;
const PASS_THRESHOLD:f32 = 0.2;
const MAX_PASS_DISTANCE:f32 = 30.;
const MAX_PASS_DEFLECTION:f32 = PI * 0.125;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin{
	fn build(&self, app: &mut App) {
		app
			.configure_loading_state(
				LoadingStateConfig::new(AssetLoadState::Startup)
				.load_collection::<PlayerAssets>(),
			)
			.add_message::<ActivePlayerSwitchMessage>()
			.add_message::<KickMessage>()
			.add_message::<SlideMessage>()
			.add_message::<StunMessage>()
			.add_message::<BallInteractionMessage>()
			.add_systems(OnEnter(GameState::Initialize), (init_markers, init_player, spawn_players).chain())
			.add_systems(Update, (update_active_marker_position, animate_player))
			.add_systems(FixedUpdate,  (stun_handler, plan_movement, (kick_event_handler, slide_event_handler, ball_control, interaction_handler) ).chain().in_set(GameSchedule::PreMovement))
			.add_systems(FixedUpdate, (switch_active_player, player_think, player_controller_action, do_movement).chain().in_set(GameSchedule::Movement))
			.add_systems(Update, (check_active_player).run_if(on_timer(Duration::from_secs_f32(0.2))))
			;
	}
}

#[derive(Component,Debug)]
#[require(MovementControl)]
#[require(TargetRotation)]
#[require(PlayerState)]
pub struct Player{
	pub distance_match_factor:f32,
	pub speed_match_factor:f32
}


impl Default for Player{
	fn default() -> Self {
		Self { distance_match_factor: DISTANCE_MATCH_FACTOR, speed_match_factor: SPEED_MATCH_FACTOR }
	}
}

#[derive(Component, Debug)]
pub struct Intercept{
	pub time:f32,
	pub direction:Vec3,
}

impl Default for Intercept{
	fn default() -> Self {
		Self { time: f32::MAX, direction: Vec3::ZERO }
	}
}


#[derive(Component)]
pub struct ActiveMarker;

#[derive(Component)]
pub struct GoalKeeper;

#[derive(Component)]
pub struct TargetRotation(Quat);

impl Default for TargetRotation{
	fn default() -> Self {
		Self(Quat::from_axis_angle(Vec3::Y,0.))
	}
}

#[derive(Message)]
pub struct ActivePlayerSwitchMessage(Entity);

#[derive(Message)]
pub struct KickMessage{
	entity:Entity,
	kick_time:f32,
}

#[derive(Message)]
pub struct SlideMessage{
	entity:Entity,
	start:bool,
}

#[derive(Message)]
pub struct BallInteractionMessage{
	pub entity:Entity,
}


#[derive(Message)]
pub struct StunMessage{
	entity:Entity,
	time_seconds:f32,
}


#[derive(Component, Default, PartialEq, Eq, Debug, Clone)]
pub enum PlayerState {
  #[default]
	None,
	KickWindup(Stopwatch),
	Recover(Timer),
	Slide(Timer),
	SlideRecover(Timer),
}


#[derive(Component, Debug,Clone)]
pub struct PlayerPosition{
	position:FormationPosition,
	coord:Vec2,
}

#[derive(Debug,  PartialEq, Clone)]
pub enum FormationPosition{
	Attack, 
	Midfield,
	Defend, 
	GoalKeeper,
}


	pub const FORMATION_THREE_THREE_FOUR:[PlayerPosition;11] = [
		PlayerPosition{ position: FormationPosition::Attack, coord:Vec2{ x:-0.8, y:0.9}},
		PlayerPosition{ position: FormationPosition::Attack, coord:Vec2{ x:0., y:0.9}},
		PlayerPosition{ position: FormationPosition::Attack, coord:Vec2{ x:0.8, y:0.9 }},
		PlayerPosition{ position: FormationPosition::Midfield, coord:Vec2{ x:-0.4, y:0.6}},
		PlayerPosition{ position: FormationPosition::Midfield, coord:Vec2{ x:0.4, y:0.6}},
		PlayerPosition{ position: FormationPosition::Midfield, coord:Vec2{ x:0., y:0.6}},
		PlayerPosition{ position: FormationPosition::Defend, coord:Vec2{x:-0.75, y:0.2}},
		PlayerPosition{ position: FormationPosition::Defend, coord:Vec2{x:0.75, y:0.2}},
		PlayerPosition{ position: FormationPosition::Defend, coord:Vec2{ x:-0.25, y:0.2}},
		PlayerPosition{ position: FormationPosition::Defend, coord:Vec2{x:0.25, y:0.2}},
		PlayerPosition{ position: FormationPosition::GoalKeeper, coord:Vec2{ x:-0.8, y:0.9}},
	];



impl PlayerState{
	pub fn can_attack(&self) -> bool{
		match self{
			PlayerState::None => true,
			PlayerState::KickWindup(_) => true,
			PlayerState::Recover(_) => false,
			PlayerState::Slide(_) => true,
			PlayerState::SlideRecover(_) => false,
		}
	}

	pub fn can_dribble(&self) -> bool{
		match self{
			PlayerState::None => true,
			PlayerState::KickWindup(_) => true,
			PlayerState::Recover(_) => false,
			PlayerState::Slide(_) => false,
			PlayerState::SlideRecover(_) => false,
		}
	}
}



#[derive(AssetCollection, Resource, Default)]
pub struct PlayerAssets {
  #[asset(path = "player.glb#Material0/std")]
  pub player_material: Handle<StandardMaterial>,
  #[asset(path = "player.glb#Scene0")]
  pub player_scene: Handle<WorldAsset>,
	#[asset(path = "player.glb")]
  pub player_gltf: Handle<Gltf>,

  #[asset(path = "marker.glb")]
	pub highlight_gltf: Handle<Gltf>,
	#[asset(path = "marker.glb#Material0/std")]
	pub marker_material: Handle<StandardMaterial>,

	pub cone_marker: Option<Handle<Mesh>>,
	pub target_marker: Option<Handle<Mesh>>,
}

fn init_markers(
	mut player_assets:ResMut<PlayerAssets>,
	gltf_assets: Res<Assets<Gltf>>,
  gltf_meshes: Res<Assets<GltfMesh>>,
  //mut meshes: ResMut<Assets<Mesh>>,
) -> Result<()> {
	let markers = gltf_assets.get(&player_assets.highlight_gltf).ok_or("Missing marker asset")?;
  let target_marker_primative = get_gltf_primative!(gltf_meshes, markers, "target_marker" );
	let cone_marker_primative = get_gltf_primative!(gltf_meshes, markers, "cone_marker" );
	player_assets.target_marker = Some(target_marker_primative.mesh.clone());
	player_assets.cone_marker = Some(cone_marker_primative.mesh.clone());
	Ok(())
}



#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAnim{
	Idle = 0,
	Run = 1,
	Sprint = 2,
	Slide = 3,
	SlideDown = 4,
	SlideUp = 5,
}

impl From<PlayerAnim> for usize {
	fn from(anim: PlayerAnim) -> Self {
		anim as usize
	}
}

fn stun_handler(
	mut stun_message_reader:MessageReader<StunMessage>,
	mut player_query:Query<&mut PlayerState, With<Player>>
){	
	for stun in stun_message_reader.read(){
		if let Ok(mut state) = player_query.get_mut(stun.entity){
			match &mut *state {
				PlayerState::None | PlayerState::KickWindup(_) => *state = PlayerState::Recover(Timer::from_seconds(stun.time_seconds, TimerMode::Once)),
				PlayerState::Recover(timer) => {
					if timer.remaining_secs() < stun.time_seconds{
						*state = PlayerState::Recover(Timer::from_seconds(stun.time_seconds, TimerMode::Once));
					}
				}
				PlayerState::Slide(_) => (),
				PlayerState::SlideRecover(timer) =>	{
					if timer.remaining_secs() < stun.time_seconds{
						*state = PlayerState::SlideRecover(Timer::from_seconds(stun.time_seconds, TimerMode::Once));
					}
				}
			}
		}
	}
}


fn init_player(
	mut anim_manager:AnimationManager<Player>,
	player_assets: Res<PlayerAssets>,
){
	info!("Initialize player animations");
	anim_manager.create_graph(player_assets.player_gltf.clone(), &["idle", "run", "sprint", "slide", "slide-down", "slide-up"]);
}

fn spawn_players(
	mut commands: Commands,
	teams_query:Query<(Entity, &Team, &PitchEnd)>,
	player_assets: Res<PlayerAssets>,
){
	let formation = FORMATION_THREE_THREE_FOUR;

	for (team_entity, team, end) in teams_query{

		for i in 0usize .. 11{
			
			let mut kit = team.kit;	
			kit.shirt_number = i as u8 +1;
			if i == 10{
				kit = team.goalie_kit;
			}

			let (facing, z_pos) = match end{
				PitchEnd::North =>(0., -2.),
				PitchEnd::South =>(PI, 2.),
			};

			let Some(position)  = formation.get(i) else{continue;};

			let id = commands.spawn((
				(
					Player{ ..default() },
					Name::new("Player"),
					kit,
					WorldAssetRoot(player_assets.player_scene.clone()),
					TeamMember(team_entity),
					Thinker,
					AiController::None,
					PlayerState::None,
					Intercept::default(),
				),
				(
					MovementControl{ direction: Vec2::ZERO, kick_timer: Stopwatch::new(), kick:false },
					Transform::default(),
					PhysicalTranslation(Vec3::new((i as f32 * 2.) - 0.75, 0., z_pos)),
					Velocity{ direction: Dir3::Y, speed: 0. },
					PhysicalRotation(Quat::from_rotation_y(facing)),
					*end,
				),
				(
					SoccerCollider,
					ColliderShape::Cylinder( CylinderTarget{ 
						direction: Dir3::Y, 
						radius: PLAYER_COLLISION_RADIUS, 
						length: PLAYER_HEIGHT,
					}),
					ColliderType::Player,
					//Restitution(PLAYER_RESTITUTION),
					PitchCollisionZone::ANY,
					position.clone(),
				)
				
			))
			.observe(init_player_animations)
			.observe(init_player_skin)
			.id();
			if i == 10{
				commands.entity(id).insert(GoalKeeper);

			}

			info!("spawned player {}", id);
			//cheat and make north player 1 active for now
			if i == 0 && *end == PitchEnd::North{
				//commands.entity(id).insert(ActivePlayer);
				info!("Player {}", id);
			}
		}
	}
	

//spawn active marker
	commands.spawn((
		ActiveMarker,
		Mesh3d(player_assets.cone_marker.clone().expect("Cone marker not loaded")),
		MeshMaterial3d(player_assets.marker_material.clone()),
		Transform::from_xyz(0.,0.,0.,),
		Visibility::Hidden,
		NotShadowCaster,
	));

}

fn init_player_skin(
	event:On<WorldInstanceReady>,
	children:Query<&Children>,
	player_query:Query<&KitConfiguration, With<Player>>,
	material_query:Query<Entity, With<MeshMaterial3d<StandardMaterial>>>,
	mut kit_generator:KitGenerator,
	player_assets: Res<PlayerAssets>,
	mut commands:Commands,
){
	info!("init skin");
	for child in children.iter_descendants(event.entity){
		if let Ok(mesh_entity) = material_query.get(child) 
			&& let Ok(kit) = player_query.get(event.entity) {
			let texture_handle = kit_generator.get_or_generate_kit(*kit);
			let material_handle = kit_generator.make_material(player_assets.player_material.clone(), texture_handle);
			commands.entity(mesh_entity).insert(MeshMaterial3d(material_handle));
			break;
		}
  }
}

fn init_player_animations(
	event:On<WorldInstanceReady>,
	mut anim_manager:AnimationManager<Player>,
){
	anim_manager.attach_animation(event.entity, PlayerAnim::Idle.into());
}


fn update_active_marker_position(
	active_player_query:Query<&GlobalTransform, (With<ActiveControl>, With<Player>)>,
	marker:Single<(&mut Transform, &mut Visibility), With<ActiveMarker>>,
	time:Res<Time>,
){
	let (mut transform, mut visible) = marker.into_inner();
	if active_player_query.is_empty() {
		*visible = Visibility::Hidden;
	}
	else{
		for player_transform in active_player_query{
			transform.translation = player_transform.translation() + Vec3::new(0.,0.,0.);
			transform.rotate_local_y(time.delta_secs());
			*visible = Visibility::Visible;
		}
	}
}

fn animate_player(
	query:Query<(&PlayerState, &Velocity, Entity), With<Player>>,
	//mut animator_query:Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
	mut animation_manager:AnimationManager<Player>,
){
	for (state, velocity, entity) in query{
		match state {
			PlayerState::None => (),
			PlayerState::KickWindup(_) => (),
			PlayerState::Recover(_) => (),
			PlayerState::Slide(_) => continue,
			PlayerState::SlideRecover(_) => continue,
		};

		if velocity.speed < EPSILON_TOLERANCE{
			animation_manager.set_animation(entity, PlayerAnim::Idle.into(), 0.2, 1.0, true);
		}
		else{
			animation_manager.set_animation(entity, PlayerAnim::Sprint.into(), 0.2, (velocity.speed / PLAYER_SPEED) .clamp(0.1,1.0), true);
		}
	}
}


fn plan_movement(
	query:Query<(Entity, &mut PlayerState, &mut MovementControl, &mut TargetRotation, &mut Velocity, &PhysicalTranslation), With<Player>>,
	ball:Single<&PhysicalTranslation, With<Ball>>,
	time:Res<Time<Fixed>>,
	mut kick_message_writer:MessageWriter<KickMessage>,
	mut slide_message_writer:MessageWriter<SlideMessage>,
){
	for (entity, mut state,  movement, mut target_rotation, mut velocity, translation) in query{
		match &mut *state{
			PlayerState::None => {
				if movement.kick{	


					if ball.0.distance_squared(translation.0) > PLAYER_SLIDE_MIN_DISTANCE * PLAYER_SLIDE_MIN_DISTANCE{
						slide_message_writer.write(SlideMessage { entity, start:true });
						*state = PlayerState::Slide(Timer::from_seconds(PLAYER_SLIDE_TIME, TimerMode::Once))
					}
					else{
						*state = PlayerState::KickWindup(Stopwatch::new());
					}
				}
			},
			PlayerState::KickWindup( stopwatch) => {
				stopwatch.tick(time.delta());
				//unleash the kick?
				if !movement.kick{
					let kick_time = stopwatch.elapsed_secs();
					*state = PlayerState::Recover(Timer::from_seconds(KICK_RECOVERY_TIME, TimerMode::Once));
					kick_message_writer.write(KickMessage{ entity, kick_time });					
				}
			},
			PlayerState::Recover(timer) =>{
				timer.tick(time.delta());
				if timer.is_finished(){
					*state = PlayerState::None;
				}
			},
			PlayerState::Slide(timer) => {
				timer.tick(time.delta());
				velocity.speed = PLAYER_SLIDE_SPEED * (1.0 - timer.fraction().powf(3.0));
				//info!("speed {}", velocity.speed);
				if timer.is_finished(){
					*state = PlayerState::SlideRecover(Timer::from_seconds(PLAYER_SLIDE_RECOVERY_TIME, TimerMode::Once));
				}
				continue;
			},
			PlayerState::SlideRecover(timer) => {
				slide_message_writer.write(SlideMessage { entity, start:false });
				timer.tick(time.delta());
				if timer.is_finished(){
					*state = PlayerState::None;
				}
				continue;
			},
		}

	//rotation.0 = rotation.0.rotate_towards(target_rotation.0, delta_secs * PLAYER_TURN_SPEED * PI);
		let movement_3d = Vec3::new(movement.direction.x, 0.0, movement.direction.y);
		if let Ok((dir, length)) =  Dir3::new_and_length(movement_3d){
			target_rotation.0 = Quat::from_rotation_arc(Vec3::Z, dir.xyz());
			velocity.speed = length * PLAYER_SPEED;
			velocity.direction = dir;
		}
		else{
			velocity.direction = Dir3::Y;
			velocity.speed = 0.;
		}	
	}
}

fn do_movement(
	query:Query<(&Velocity, &mut PhysicalTranslation, &mut PhysicalRotation, &TargetRotation), With<Player>>,
		time:Res<Time<Fixed>>,
){
	let delta_secs = time.delta_secs();
	for (velocity, mut translation, mut rotation, target_rotation) in query{
		rotation.0 = rotation.0.rotate_towards(target_rotation.0, delta_secs * PLAYER_TURN_SPEED * PI);
		//TODO: Collision detection!
		translation.0 += velocity.direction * velocity.speed * delta_secs;
	}
}

const ACTIVE_PLAYER_TRANSITION_DISTANCE:f32 = 15.0;

fn check_active_player(
	mut message_writer:MessageWriter<ActivePlayerSwitchMessage>,
	ball:Single<(&PhysicalTranslation, &Velocity), With<Ball>>,
	teams:Query<&TeamMembers, With<PlayerControlled>>,
	player_query:Query<(&PhysicalTranslation, Option<&ActiveControl>)>,
){
	//info!("check active");
	let (translation, velocity) = ball.into_inner();
	//position in half a second
	let projected_position = translation.0 + velocity.to_vec3() * 0.5;
	for team_members in &teams{
		let mut transition = true;
		let mut closest_entity:Option<Entity> = None;
		let mut closest_distance = f32::MAX;
		let mut active_player:Option<Entity> = None;
		for &team_member in team_members{

			if let Ok((translation, active)) = player_query.get(team_member){
				let dist = translation.0.distance_squared(projected_position);
				if dist < closest_distance{
					closest_entity = Some(team_member);
					closest_distance = dist;
				}
				if active.is_some(){
					active_player = Some(team_member);
					if dist < ACTIVE_PLAYER_TRANSITION_DISTANCE * ACTIVE_PLAYER_TRANSITION_DISTANCE{
						//looking for new player
						transition = false;
					}
				}
			}
		}
		if transition && closest_entity != active_player
			&& let Some(new_active) = closest_entity{
				message_writer.write(ActivePlayerSwitchMessage(new_active));
			}
	}
}



fn switch_active_player(
	mut message_reader:MessageReader<ActivePlayerSwitchMessage>,
	player_query:Query<&TeamMember>,
	team_query:Query<Option<&PlayerControlled>>,
	previous_player_query:Query<(&TeamMember, Entity),With<ActiveControl>>,
	mut commands:Commands,
){
	for message in message_reader.read(){
		let Ok(team) = player_query.get(message.0) else {
			continue;
		};  
		//check the team is player controlled
		let Ok(Some(_)) = team_query.get(team.0) else{ continue; } ;

		for (player_team, entity) in previous_player_query{
			if player_team.0 == team.0{
				//switch to same user null-op
				if entity == message.0{ return; }
				commands.entity(entity).remove::<ActiveControl>();
				break;
			}
		}
		commands.entity(message.0).insert(ActiveControl{ team: team.0 });
	}
}



#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
pub enum AiController{
	#[default]
	None,
	MoveTo(Vec3),
	Dribble(Vec3),
}

fn player_think(
	match_state:Res<MatchState>,
	players:Query<(Entity, &PitchEnd, &PhysicalTranslation, &PlayerPosition, &mut AiController, &mut Intercept), (With<Player>, With<ThinkNext>, Without<ActiveControl>)>,
){
	for (entity, side, translation, position, mut ai_controller, mut intercept) in players{
		if let Some(new_intercept) = calculate_intercept(translation.0, PLAYER_SPEED, match_state.ball_location, match_state.ball_average){
			*intercept = new_intercept;
		}
		else{
			*intercept = Intercept::default();
		}

		let (us, them) = match side{
			PitchEnd::North => (&match_state.north_team, &match_state.south_team),
			PitchEnd::South => (&match_state.south_team, &match_state.north_team),
		};
		//do we have the ball
		if match_state.team_posession == Some(*side){
			//do i have the ball???
			if match_state.possession == Some(entity){
				//TODO: decide pass, dribble or shoot!
				player_think_possess(entity, &side, &position, translation.0, &intercept, &us, &them, &match_state, &mut ai_controller);
			}
			else{
				player_think_offence(entity, &side, &position, translation.0, &intercept, &us, &them, &match_state, &mut ai_controller);
			}
		} 
		else{
			//TODO: decide press attack, mark players, hold formation
			player_think_defend(entity, &side, &position, translation.0, &intercept, &us, &them, &match_state, &mut ai_controller);
		}

		//*ai_controller = AiController::None;
	}
}

fn player_think_possess(
	entity:Entity, 
	end:&PitchEnd,
	position:&PlayerPosition,
	translation:Vec3,
	intercept:&Intercept,
	us:&Vec<PlayerSnapshot>,
	them:&Vec<PlayerSnapshot>,
	match_state:&MatchState,
	ai_controller:&mut AiController,
) {


	let goal = Vec3::new(0.,0.,match_state.half_width * end.to_coord_multiplier());
	*ai_controller = AiController::Dribble(goal - translation);
}

fn player_think_offence(
	entity:Entity, 
	end:&PitchEnd,
	position:&PlayerPosition,
	translation:Vec3,
	intercept:&Intercept,
	us:&Vec<PlayerSnapshot>,
	them:&Vec<PlayerSnapshot>,
	match_state:&MatchState,
	ai_controller:&mut AiController,
) {
		*ai_controller = match position.position{
			FormationPosition::Attack | 
			FormationPosition::Defend | 
			FormationPosition::Midfield |
			FormationPosition::GoalKeeper => 
				//AiController::MoveTo(calculate_formation(translation, position.coord, &end, &match_state, false)),
				AiController::None,
		}
	}

fn player_think_defend(
	entity:Entity, 
	end:&PitchEnd,
	position:&PlayerPosition,
	translation:Vec3,
	intercept:&Intercept,
	us:&Vec<PlayerSnapshot>,
	them:&Vec<PlayerSnapshot>,
	match_state:&MatchState,
	ai_controller:&mut AiController,
) {
	let Some(index) = us.iter().position(|player| player.entity == entity)else{ return; };
	let Some(snapshot) = us.get(index) else{ return;};

	info!("player: {} team: {:?} index: {} intercept time:{}", entity, end, index, snapshot.intercept_time);
	if index < 2 && snapshot.intercept_time < 3.{
		*ai_controller = AiController::MoveTo(intercept.direction);
	}
	else{
		*ai_controller = match position.position{
			FormationPosition::Attack | 
			FormationPosition::Defend | 
			FormationPosition::Midfield |
			FormationPosition::GoalKeeper => 
				AiController::MoveTo(calculate_formation(translation, position.coord, &end, &match_state, false)),
		};
	}
}

const POSITION_DISTANCE_VARIANCE:f32 = 0.5;


fn calculate_formation(
	translation:Vec3,
	formation_pos:Vec2, 
	end:&PitchEnd,
	match_state:&MatchState,
	attack:bool,
)->Vec3{
	let side_multiplier = match end{
			PitchEnd::North => 1.,
			PitchEnd::South => -1.,
	};
	let ball_loc = match_state.ball_location.z;
	let mut position_depth = match_state.half_length + (ball_loc * side_multiplier); 
	if attack{
		position_depth *= 1.5;
	}
	position_depth = position_depth.clamp(0.2 * match_state.half_length, 1.95 * match_state.half_length);

	Vec3::new(formation_pos.x * match_state.half_width,  0., ((position_depth * formation_pos.y)- match_state.half_length)* side_multiplier)
}



//calculates intercept point and time
fn calculate_intercept(
	player_pos:Vec3,
	player_max_speed:f32,
	ball_pos:Vec3,
	ball_vel:Vec3,
) ->Option<Intercept>{
	let diff = ball_pos.xz() - player_pos.xz();
	let dist_squared = diff.length_squared();
	let ball_vel_2d = ball_vel.xz();
	if dist_squared < MAX_CONTROL_DISTANCE * MAX_CONTROL_DISTANCE{
		return Some(Intercept{ time: 0., direction:ball_pos });
	}
	let a = ball_vel_2d.length_squared() - player_max_speed * player_max_speed;
	let b = 2.0 * diff.dot(ball_vel_2d);
	let c = dist_squared;

	let intercept_time = 
		if a.abs() < EPSILON_TOLERANCE{
			if b.abs() < EPSILON_TOLERANCE{ return None; }
			let time = -c / b;
			if time > 0. { time } else { return None; }  
		}
		else{
			let disc = b * b - 4.0 * a * c;
			//ball moving away faster thanplayer can catch
			if disc < 0.{ return None; }
			let disc_sqrt = disc.sqrt();
			let t1 = (-b - disc_sqrt) / (2. * a);
			let t2 = (-b + disc_sqrt) / (2. * a); 
			match (t1 > 0., t2 > 0.)  {
				(true, true) => t1.min(t2),
				(true, false) => t1,
				(false, true) => t2,
				(false, false) => return None,
			}
		};
	let intercept_point = ball_pos + ball_vel * intercept_time;
	Some(Intercept{ time: intercept_time, direction:intercept_point.with_y(0.) })
}

fn player_controller_action(
	players:Query<(&AiController,&PhysicalTranslation, &mut MovementControl), (With<Player>, Without<ActiveControl>)>,
){
	for (controller, translation, mut movement) in players{
		match controller {
			AiController::None => 	movement.direction = Vec2::ZERO,
			AiController::MoveTo(target) => {
				let diff = target - translation.0;
				movement.direction = diff.xz().normalize_or_zero();
			},
			AiController::Dribble(dir) => {
				movement.direction = dir.xz().normalize_or_zero();
				
			},
		}
	}
}



/*
//AI player think
fn player_think_old(
	match_state:Res<MatchState>,
	players:Query<(&PhysicalTranslation, &PitchEnd, &Position, &mut MovementControl, &mut TargetRotation, ), (With<Player>, With<ThinkNext>, Without<ActiveControl>)>,
){
	for (translation, end, position,  mut movement, mut target_rotation) in players{
		//are we top or bottom
		
		let side_multiplier = match end {
			PitchEnd::North => 1.,
			PitchEnd::South => -1.,
		};
		
		//are we defending
		let attacking = match_state.attack == Some(*end);
		let ball_loc = match_state.ball_location.z;
		let mut position_depth = match_state.half_length + (ball_loc * side_multiplier); 
		if attacking{
			position_depth *= 1.5;
		}
		position_depth = position_depth.clamp(0.2 * match_state.half_length, 1.95 * match_state.half_length);

		let target_position = Vec2::new(position.0.x * match_state.half_width,  ((position_depth * position.0.y)- match_state.half_length)* side_multiplier);
		let diff = target_position - translation.0.xz();
		let dist_squared= diff.length_squared();
		
		if dist_squared > POSITION_DISTANCE_VARIANCE * POSITION_DISTANCE_VARIANCE{
			movement.direction = diff.normalize_or_zero();
			if dist_squared < POSITION_REDUCED_SPEED_DISTANCE * POSITION_REDUCED_SPEED_DISTANCE{
				movement.direction *= POSITION_REDUCED_SPEED_FACTOR;
			}
			//movement.target_angle = movement.direction.to_angle();
			//info!("moving to target:{} position:{} movement:{} diff:{} attacking:{} top:{}",target_position, position.0, movement.direction, diff, attacking, top );
		}
		else{
			movement.direction = Vec2::ZERO;
			let diff = match_state.ball_location.with_y(0.) - translation.0.with_y(0.);
			target_rotation.0 = Quat::from_rotation_arc(Vec3::Z, diff.normalize_or_zero());
		}
	}
}
 */


fn slide_event_handler(
	mut commands:Commands,
	mut slide_message_reader:MessageReader<SlideMessage>,
	mut player_query:Query<(&TargetRotation, &mut Velocity), Without<Ball>>,
	child_query:Query<&PhysicalChildren>,
	mut animation_manager:AnimationManager<Player>,
	game_gizmos:Res<GameGizmoStore>,
){
	for message in slide_message_reader.read(){
		let Ok((target_rotation, mut velocity)) = player_query.get_mut(message.entity) else{
			continue;
		};
		let gizmo_handle = game_gizmos.sphere_colours.get(&GizmoColour::Red).expect("missing colour gizmo");

		match message.start{
			true=>{ 
				velocity.direction = Dir3::new_unchecked(target_rotation.0 * Vec3::Z);
				velocity.speed = PLAYER_SLIDE_SPEED;
				animation_manager.set_animation(message.entity, PlayerAnim::Slide.into(), 0.2, 1.0, false);
				commands.spawn((
					Name::new("slide collider"),
					SoccerCollider,
					ColliderShape::Sphere(SphereTarget{ radius: SLIDE_COLLIDER_RADIUS }), 
					Restitution(0.1), 
					PitchCollisionZone::ANY,
					PhysicalParent(message.entity),
					ChildPhysicalOffset(Vec3::new(0., BALL_GROUND_LEVEL ,SLIDE_OFFSET_DISTANCE)),
					Gizmo{
						handle:gizmo_handle.clone(),
						..default()
					},
					Transform::from_scale(Vec3::splat(SLIDE_COLLIDER_RADIUS)),
					ColliderType::Tackle(false),
				));
			},
			false=>{ 
				velocity.speed = 0.0;
				animation_manager.set_animation(message.entity, PlayerAnim::SlideUp.into(), 0.2, 1.0, false);
				if let Ok(children) = child_query.get(message.entity){
					for child in children.iter(){
						commands.entity(child).despawn();
					}
				}
			},
		}
	}
}

const STUN_RADIUS:f32 = 3.;
const STUN_DURATION:f32 = 0.25;


fn interaction_handler(
	mut message_reader:MessageReader<BallInteractionMessage>,
	mut stun_message_writer:MessageWriter<StunMessage>,
	match_state:Res<MatchState>,
	mut collider_query:Query<(&mut ColliderType, &PhysicalParent), Without<Ball>>,
	player_query:Query<(&Velocity, &MovementControl, &TeamMember, &PitchEnd), (Without<PhysicalParent>, Without<Ball>)>,
	mut ball_valocity_adjust_writer:MessageWriter<BallAdjustMessage>,
){
	for message in message_reader.read(){
		let Ok((mut collider_type, parent_entity)) = collider_query.get_mut(message.entity) else { continue;};
		let Ok((velocity, movement, team, end)) = player_query.get(parent_entity.0) else{ continue;};

		match &mut *collider_type{
			ColliderType::None => (),
			ColliderType::Tackle(connected) => { 

				if *connected { continue; }
				*connected = true },
			ColliderType::Sensor => (),
			ColliderType::Player => {},
		}
		let movement_3d = Vec3::new(movement.direction.x, 0.0, movement.direction.y);
		//TODO: limit to 45degrees from motion path
		let shoot_dir = Dir3::new(movement_3d).unwrap_or(velocity.direction);
		let power = velocity.speed / PLAYER_SLIDE_SPEED;
		info!("Tackle! {}", power);

 		ball_valocity_adjust_writer.write(BallAdjustMessage { absolute: false, velocity: shoot_dir * velocity.speed, after_touch:Some(team.0) });
		

		//stun the opposition momentarily
		let opposition = match end{
				PitchEnd::North => &match_state.south_team,
				PitchEnd::South => &match_state.north_team,
		};
		for player in opposition{
			if (player.translation - match_state.ball_location).length_squared() < STUN_RADIUS * STUN_RADIUS{
				stun_message_writer.write(StunMessage { entity: player.entity, time_seconds: STUN_DURATION });
			}
		}
	}
}


struct Candidate{
	entity:Entity,
	speed_match:f32,
	distance_match:f32,
	to_control_point:Vec3,
	control_factor:f32,
	velocity:Vec3,
	active:bool,
}


fn ball_control(
	presure:Res<BallPressure>,
	ball:Single<( &Velocity, &PhysicalTranslation), With<Ball>>,
	players:Query<(Entity, &Player, &PhysicalTranslation, &PhysicalRotation, &Velocity,  &PlayerState, &PitchEnd, Option<&ActiveControl>), Without<Ball>>,
	mut gizmos: Gizmos,
	time:Res<Time<Fixed>>,
	mut ball_valocity_adjust_writer:MessageWriter<BallAdjustMessage>,
	mut active_player_writer:MessageWriter<ActivePlayerSwitchMessage>,
	mut posession_writer:MessageWriter<PossesionMessage>,
){
	let ( ball_velocity,  ball_translation) = ball.into_inner();
	if ball_translation.0.y > MAX_DRIBBLE_HEIGHT{ return; } //no dribbling high balls!
	let ball_velocity = ball_velocity.to_vec3();

	let mut north:Vec<Candidate> = Vec::new();
	let mut south:Vec<Candidate> = Vec::new();

	for (entity, player, translation, rotation, velocity, player_state, end, active) in players.iter(){
		if !player_state.can_dribble()
		 || translation.0.distance_squared(ball_translation.0) > BROAD_PASS_CONTROL_DISTANCE * BROAD_PASS_CONTROL_DISTANCE
		{ continue; }
		
		let to_control_point = to_nearest_control_point(ball_translation.0, translation.0, rotation.0);
		let dist_squared = to_control_point.length_squared();
		if dist_squared > MAX_CONTROL_DISTANCE * MAX_CONTROL_DISTANCE
		{ continue; }

		//distance from ball to player control spot
		let dist = dist_squared.sqrt();
		//control factor is a smooth=step calculated effectiveness of player control
		let control_factor = (1. -(dist / MAX_CONTROL_DISTANCE)).smoothstep(0., 1.);
		
		let candidate = Candidate{ 
			entity, 
			speed_match:player.speed_match_factor, 
			distance_match:player.distance_match_factor, 
			control_factor, 
			to_control_point, 
			velocity: velocity.to_vec3(), 
			active: active.is_some()  
		};
		match end {
			PitchEnd::North => north.push(candidate),
			PitchEnd::South => south.push(candidate),
		}
	}

	let compute_influence = |candidates: &[Candidate], pressure:f32| -> (Vec3, Option<Entity>, Option<Entity>, f32) {
		let mut active_switch:Option<Entity> = None;
		if candidates.len() == 0{
			return (Vec3::ZERO, None, None, 0.);
		}
		//is active player in there
		let active = candidates.iter().find(|p| { p.active });
		//closest
		let Some(closest) = candidates.iter().max_by(|x,y| {  x.control_factor.total_cmp(&y.control_factor) }) else{ panic!("Failed to find closest player"); };
		//switch player if closest has over a threshold control
		if active.is_none() && closest.control_factor > 0.8{
			active_switch = Some(closest.entity);
		}
		let target = active.unwrap_or(closest);
		//support factor 
		let support_factor:f32 = {if candidates.len() > 1{
			//sum supporting control from proximal players
			let support_sum:f32 = (candidates.iter().map(|p| p.control_factor).sum::<f32>()) - closest.control_factor;
			//each contributes 25% effort max of 0.4
			1. + (support_sum * 0.25).max(0.4)
		}
		else{ 
			1.
		}};
		let combined_control = closest.control_factor * support_factor;
		let control_force = -target.to_control_point * closest.distance_match;
		let vel_diff = target.velocity - ball_velocity;
		let speed_match_force = vel_diff * target.speed_match;		
		let total_force = (speed_match_force + control_force) * combined_control  * (1.0 - pressure);
		(total_force, active_switch, Some(closest.entity), closest.control_factor)		
	};

	let (north_force, north_active_switch, north_closest, north_closest_power) = compute_influence(&north, presure.south);
	let (south_force, south_active_switch, south_closest, south_closest_power) = compute_influence(&south, presure.north);

	gizmos.arrow(ball_translation.0, ball_translation.0 + north_force, bevy::color::palettes::css::BLUE);
	gizmos.arrow(ball_translation.0, ball_translation.0 + south_force, bevy::color::palettes::css::RED);

	//send message applyingnew forces
	ball_valocity_adjust_writer.write(BallAdjustMessage { absolute:false, velocity: time.delta_secs() * (south_force + north_force), after_touch:None });
	//update who's in possession
	let possesor = 
		if north_closest_power.max(south_closest_power) < 0.8{ None }
		else if north_closest_power == south_closest_power { None} 
		else if  north_closest_power > south_closest_power  { north_closest} else { south_closest }; 


	//info!("north power: {} active:{:?}, south power: {} active: {:?}", north_closest_power, north_active, south_closest_power, south_active);

	posession_writer.write(PossesionMessage{ entity:possesor });

	if let Some(north_active_switch) = north_active_switch{
		active_player_writer.write(ActivePlayerSwitchMessage(north_active_switch));
	}
	if let Some(south_active_switch) = south_active_switch{
		active_player_writer.write(ActivePlayerSwitchMessage(south_active_switch));
	}
}



fn kick_event_handler(
	mut kick_message_reader:MessageReader<KickMessage>,
	mut active_player_message_writer:MessageWriter<ActivePlayerSwitchMessage>,
	player_query:Query<(&PhysicalTranslation, &PhysicalRotation, &TargetRotation, &PitchEnd, &TeamMember), Without<Ball>>,
	ball:Single<&PhysicalTranslation, With<Ball>>,
	match_state:Res<MatchState>,	
	mut ball_writer:MessageWriter<BallAdjustMessage>,
){
	if kick_message_reader.is_empty(){
		return;
	}

	let ball_translation = ball.into_inner();
	for message in kick_message_reader.read(){
		let Ok((player_translation, player_rotation, target_rotation, end, team)) = player_query.get(message.entity) else {
			continue; 
		};
		let to_control_point = to_nearest_control_point(ball_translation.0, player_translation.0, player_rotation.0);
		//cant kick when ball beyond control distance
		if to_control_point.length_squared() > MAX_CONTROL_DISTANCE * MAX_CONTROL_DISTANCE{
			continue;
		}
		let shoot_dir = target_rotation.0 * Vec3::Z;
		let kick_time = message.kick_time;


		if kick_time > PASS_THRESHOLD{
			// big kick
			let power = (kick_time / MAX_POWER_HOLD).min(1.0);
			info!("Shoot {}", power);
			let shot = shoot_dir.with_y(power * 0.15) * power * 60.;
			ball_writer.write(BallAdjustMessage { absolute: true, velocity: shot, after_touch: Some(team.0) });
		}	
		else{
			//pass

			let pass_candidates = match end{
				PitchEnd::North=> &match_state.north_team,
				PitchEnd::South => &match_state.south_team,
			};

			let mut best_distance_angle:Option<f32> = None;
			let mut best_pass_candidate:Option<PlayerSnapshot> = None;

			for candidate in pass_candidates{
				//dont pass to yourself that'd be dumb!
				if candidate.entity == message.entity{ continue; }

				let diff = candidate.translation - player_translation.0;
				if diff.length_squared() > MAX_PASS_DISTANCE * MAX_PASS_DISTANCE{ continue; }
				let angle = diff.angle_between(shoot_dir).abs();
				if angle < MAX_PASS_DEFLECTION {
					let distance_angle = (0.2 + angle) * diff.length();
					if best_distance_angle.is_none() || best_distance_angle > Some(distance_angle){
						best_distance_angle = Some(distance_angle);
						best_pass_candidate = Some(candidate.clone());
					}
				}
			}
			if let Some(candidate) = best_pass_candidate {
				let diff = candidate.translation - player_translation.0;
				let dist = diff.length();
				let eta = dist / PASS_SPEED;
				let predicted_location = candidate.translation + candidate.velocity * eta;
				let shoot_vector = (predicted_location - player_translation.0).normalize();


				ball_writer.write(BallAdjustMessage { absolute: true, velocity: shoot_vector * PASS_SPEED, after_touch: None });
				info!("Pass to {} travel time {}", candidate.entity, eta);
				active_player_message_writer.write(ActivePlayerSwitchMessage(candidate.entity));
			}
			else{
				ball_writer.write(BallAdjustMessage { absolute: true, velocity: shoot_dir * PASS_SPEED, after_touch: Some(team.0) });
			}
			
		}
	}
}


pub fn to_nearest_control_point(ball_translation:Vec3, player_translation:Vec3, player_rotation:Quat)->Vec3{
	let to_ball = ball_translation.xz() - player_translation.xz();
	let forward = player_rotation * Vec3::Z;
	let forward_2d = forward.xz();
	let angle_to_ball = -forward_2d.angle_to(to_ball);
	let target_angle = angle_to_ball.clamp(-MAX_DRIBBLE_ANGLE, MAX_DRIBBLE_ANGLE);
	//nearest control point
	let control_point = (player_translation + (forward.rotate_y(target_angle) * OPTIMAL_CONTROL_DISTANCE)).with_y(BALL_GROUND_LEVEL); 
	ball_translation - control_point
}