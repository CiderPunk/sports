use bevy::{camera::visibility::NoFrustumCulling, math::FloatPow, prelude::*, time::Stopwatch};
use std::{collections::VecDeque, f32::consts::PI};
use bevy_asset_loader::prelude::*;
use crate::{assets::AssetLoadState, ball, constants::*, game_control::{ActiveControl, MovementControl}, game_schedule::GameSchedule, game_state::GameState, helpers::*, motion::{PhysicalRotation, PhysicalTranslation, Velocity}, physics::{Collidable, ColliderShape, EPSILON_TOLERANCE, FrameMotion, HitResult, SphereSweep, SphereTarget}, player::{BallInteractionMessage, Player, PlayerState}, shared::{ColliderType, PitchCollisionZone, PitchConfiguration, Restitution, SoccerCollider}};

const BALL_SCALE: f32 = 0.5;
pub const BALL_RADIUS:f32 = 0.25 * BALL_SCALE;
pub const BALL_GROUND_LEVEL:f32 = BALL_RADIUS + EPSILON_TOLERANCE ;
const GRAVITY_DOWN:f32 = 9.8;
const GRAVITY:Vec3 = Vec3::new(0., -GRAVITY_DOWN, 0.);
const BALL_RESTITUTION:f32 = 0.8;
//air damping
const DRAG_COEFFICIENT:f32 = 0.3;
const AIR_DENSITY:f32 = 1.225;
const BALL_CROSS_SECTION_AREA:f32 = PI * BALL_RADIUS * BALL_RADIUS; //0.038;
const AIR_DAMPING:f32 = 0.5 * AIR_DENSITY * BALL_CROSS_SECTION_AREA * DRAG_COEFFICIENT;

const ROLLING_RESISTANCE:f32 = 0.4;
const BALL_MASS:f32 = 0.43;
//don't need ball mass!
//const GROUND_DECELERATION:f32 = (BALL_MASS * GRAVITY * ROLLING_RESISTANCE) / BALL_MASS;  
const GROUND_DECELERATION:f32 = GRAVITY_DOWN * ROLLING_RESISTANCE;  

const BALL_VELOCITY_AVERAGE_FRAMES:usize = 6;

pub struct BallPlugin;
impl Plugin for BallPlugin{
	fn build(&self, app: &mut App) {
		app
			.add_message::<BallAdjustMessage>()
			.configure_loading_state(
				LoadingStateConfig::new(AssetLoadState::Startup)
				.load_collection::<BallAssets>(),
			)
			.insert_resource(BallHistory::new(BALL_VELOCITY_AVERAGE_FRAMES))
			.add_message::<PitchSensorMessage>()
			.add_systems(OnEnter(GameState::Playing), spawn_ball)
			.add_systems(FixedUpdate, (after_touch, physics).chain().in_set(GameSchedule::PreMovement))
			.add_systems(FixedUpdate, (apply_velocity_changes, do_movement, do_rotation, update_ball_history).chain().in_set(GameSchedule::Movement))



			//.add_systems(Update, (debug_ball_position).run_if(on_timer(Duration::from_secs_f32(0.5))))
			//.add_systems(Update, debug_ball_position)
		//	.add_systems(FixedUpdate, (decide_influence, update_ball).chain().in_set(GameSchedule::MoveBall))
			;
	}
}

#[derive(Message, Debug, Default)]
pub struct BallAdjustMessage{
	pub absolute:bool,
	pub velocity:Vec3,
	pub after_touch:Option<Entity>,
}

#[derive(AssetCollection, Resource)]
pub struct BallAssets {
  #[asset(path = "ball.glb#Material0/std")]
  pub ball_material: Handle<StandardMaterial>,
  #[asset(path = "ball.glb#Scene0")]
  pub ball_scene: Handle<WorldAsset>,
}



#[derive(Component, Debug)]
pub struct Ball{
	pub possession:Option<Entity>,
}

#[derive(Component)]
pub struct AfterTouch(pub Timer);

#[derive(Component, Debug)]
pub struct Rotation{
	axis:Vec3,
	speed:f32,
}

#[derive(Message)]
pub struct PitchSensorMessage{
	pub entity:Entity, 
	pub location:Vec3,
}

#[derive(Resource)]
pub struct BallHistory{
	samples:VecDeque<Vec3>,
	sum:Vec3,
	capacity:usize,
}

impl BallHistory{
	pub fn new(frames:usize) -> Self{
		Self{ 
			samples:VecDeque::with_capacity(frames),
			sum:Vec3::ZERO,
			capacity: frames,
		}
	}

	pub fn push(&mut self, vel:Vec3){
		if self.samples.len() == self.capacity{
			if let Some(last) = self.samples.pop_back(){
				self.sum -= last;
			}
		}
		self.samples.push_front(vel);
		self.sum += vel;
	}

	pub fn average(&self)->Vec3{
		let len = self.samples.len(); 
		if len == 0{
			Vec3::ZERO
		}
		else{
			self.sum / len as f32
		}
	}

	pub fn reset(&mut self){
		self.samples.clear();
		self.sum = Vec3::ZERO;
	}

}

/*
fn debug_ball_position(
	ball:Single<(&PhysicalTranslation, &WorldAssetRoot), With<Ball>>,
	mut gizmos: Gizmos,
){
	let (translation, asset_root) = ball.into_inner();
	//info!("translation {}, asset_id:{}", translation.0, asset_root.id());
	gizmos.sphere(translation.0, BALL_RADIUS, RED); //(ball_translation.0, bevy::color::palettes::css::BLUE);
}
 */

fn update_ball_history(
	ball_velocity:Single<&Velocity, With<Ball>>,
	mut ball_history:ResMut<BallHistory>,
){
	ball_history.push(ball_velocity.to_vec3());
}

fn spawn_ball(
	mut commands:Commands,
	ball_assets:Res<BallAssets>,
){
	commands.spawn((
		WorldAssetRoot(ball_assets.ball_scene.clone()),
		//Transform::from_translation(Vec3::new(0., BALL_GROUND_LEVEL ,0.)).with_scale(Vec3::splat(BALL_SCALE)),
		Transform::from_translation(Vec3::new(-30., 10. ,0.)).with_scale(Vec3::splat(BALL_SCALE)),
		Ball{
			possession: None,
		},
		SoccerCollider,
		ColliderShape::Sphere( SphereTarget{ radius: BALL_RADIUS }),
		Restitution(BALL_RESTITUTION),
		PitchCollisionZone::ANY,
		Velocity{ direction: Dir3::X, speed:7.4 },
		PhysicalTranslation(Vec3::new(-30.,10. ,0.)),
		PhysicalRotation(Quat::IDENTITY),
		Rotation { axis: Vec3::X, speed: 0. },
		NoFrustumCulling,
		MovementControl{ direction: Vec2::ZERO, kick:false, kick_timer:Stopwatch::new() },
	)).observe(add_aftertouch);
}

fn add_aftertouch(
	event:On<Add<AfterTouch>>,
	mut ball_query:Query<&mut MovementControl>
){
	if let Ok(mut movement) = ball_query.get_mut(event.entity){
		movement.direction = Vec2::ZERO;
	}
}

#[derive(Debug, Copy, Clone)]
struct ControlCandidate{
	dist_squared:f32,
	entity:Entity, 
	to_control_point:Vec3,
	velocity:Velocity,
}

fn apply_velocity_changes(
	mut commands:Commands,
	mut message_reader:MessageReader<BallAdjustMessage>,
	ball:Single<(Entity, &mut Velocity), With<Ball>>,
){
	if message_reader.is_empty() { return; }

	let (ball_entity, mut ball_velocity) = ball.into_inner();
	let mut velocity = ball_velocity.to_vec3();
	for message in message_reader.read(){
		if message.absolute {
			velocity = message.velocity;
			if let Some(after_touch_controller) = message.after_touch{
				commands.entity(ball_entity).insert((
					ActiveControl{ team:after_touch_controller },
					AfterTouch(Timer::from_seconds(0.5, TimerMode::Once))
				));
			}
			break;
		} 
		else {
			velocity += message.velocity;		
		}
	}
	message_reader.clear();
	*ball_velocity = Velocity::from_vec3(velocity).unwrap_or(Velocity::ZERO);
}

fn after_touch(
	mut commands:Commands,
	ball:Single<(Entity, &mut Velocity, &mut AfterTouch, &MovementControl)>,
	time:Res<Time<Fixed>>,
){
	let (entity, mut velocity, mut aftertouch, movement_control) = ball.into_inner();
	if aftertouch.0.tick(time.delta()).is_finished(){
		commands.entity(entity).remove::<AfterTouch>();
	}
	if movement_control.direction.length_squared() > EPSILON_TOLERANCE{
		let ball_dir_2d = velocity.direction.xz().normalize_or_zero();
		let lateral_deviation = ball_dir_2d.perp_dot(movement_control.direction);
		let ball_right = Vec2{ x: ball_dir_2d.y, y: -ball_dir_2d.x };
		let ball_force = ball_right * lateral_deviation * velocity.speed * 0.017;
		let mut velocity_vec = velocity.to_vec3();
		velocity_vec += Vec3{ x: -ball_force.x, y: 0., z: -ball_force.y };
		*velocity = Velocity::from_vec3(velocity_vec).unwrap_or(Velocity::ZERO);
	}
}



fn physics(
	ball:Single<( &mut PhysicalTranslation, &mut Velocity, &mut Rotation), With<Ball>>,
	time:Res<Time<Fixed>>,
){
	let (mut translation, mut ball_velocity, mut ball_rotation) = ball.into_inner();
	let mut velocity = ball_velocity.to_vec3();
	let mut is_on_ground = false;
	//ball in the air, apply gravity!
	if translation.0.y > BALL_GROUND_LEVEL + EPSILON_TOLERANCE{
		//info!("Airborn {} > {}" , translation.0.y, BALL_RADIUS + EPSILON_TOLERANCE);
		let force = AIR_DAMPING * ball_velocity.speed.squared();
		let deceleration = force / BALL_MASS;
		let delta_v = ((-ball_velocity.direction * deceleration) + GRAVITY) * time.delta_secs();
		velocity += delta_v;
	}
	else{
	
		translation.0.y = BALL_GROUND_LEVEL;
		if velocity.y.abs() < EPSILON_TOLERANCE{
			velocity.y = 0.;
		}
		is_on_ground = true;
		let damping_deceleration = (ball_velocity.direction.xz()) * GROUND_DECELERATION * time.delta_secs(); 
		if damping_deceleration.length_squared() > ball_velocity.speed.squared(){
			velocity = Vec3::ZERO;
		}
		else{
			velocity -= Vec3::ZERO.with_xz(damping_deceleration);
		}
	}
	*ball_velocity = Velocity::from_vec3(velocity).unwrap_or(Velocity::ZERO);
	if is_on_ground{
		if ball_velocity.speed > EPSILON_TOLERANCE{
			ball_rotation.axis = ball_velocity.direction.cross(Vec3::Y).normalize_or_zero();
			ball_rotation.speed = ball_velocity.speed / (2. * PI * BALL_RADIUS);
		}
		else{
			ball_rotation.speed = 0.;
		}
	}
}

fn do_rotation(
	ball:Single<(&mut PhysicalRotation, &Rotation), With<Ball>>,
	time:Res<Time<Fixed>>,
){

	let (mut rotation, rotation_spec) = ball.into_inner();
	let delta_rotation = Quat::from_axis_angle(rotation_spec.axis, rotation_spec.speed * time.delta_secs());
	rotation.0 = (delta_rotation * rotation.0).normalize();
}

fn do_movement(
	mut commands:Commands,
	ball:Single<(Entity, &mut PhysicalTranslation, &mut Velocity, &Ball)>,
	colliders:Query<(Entity, &ColliderShape, &ColliderType, &PitchCollisionZone, &Restitution, &PhysicalTranslation, Option<&Velocity>, &Name), (With<SoccerCollider>, Without<Ball>)>,
	//collider_type_query:Query<&ColliderType>,
	time:Res<Time<Fixed>>,
	pitch_config:Res<PitchConfiguration>,
	mut pitch_sensor_writer:MessageWriter<PitchSensorMessage>,
	mut ball_interaction_writer:MessageWriter<BallInteractionMessage>,
){
	let (ball_entity, mut translation, mut ball_velocity, ball) = ball.into_inner();
	//let ball_translation = translation.0;
	let low_speed = ball_velocity.speed < PASS_SPEED && translation.0.y < MAX_DRIBBLE_HEIGHT;
	let mut ball_movement =  ball_velocity.as_frame_motion(translation.0, 0., time.delta_secs());
	let mut time_offset = 0.;
	let mut collision_count:usize = 0;
	let mut delta = time.delta_secs();

	let mut sensors_collided:Vec<Entity> = vec![];
	while delta > 0. && collision_count < 3 {
		let  area_filter = pitch_config.get_pitch_collision_zone(ball_movement.origin);
		let sphere_sweep = SphereSweep{ 
			start: translation.0, 
			movement: ball_movement,
			radius: BALL_RADIUS,
		};
		let mut nearest:Option<HitResult> = None;
		let mut target_velocity = Vec3::ZERO;
		let mut nearest_restitution = 0.;
		let mut nearest_type = ColliderType::None;
		

		//info!("pitch_mask {:?}", filter);

		for (entity, shape, collider_type, pitch_area, restitution, translation, velocity, name) in colliders{
			if ball.possession == Some(entity) ||
				sensors_collided.contains(&entity){ continue; }
			
			//info!("collision test {}", name);
			if !area_filter.contains(*pitch_area) { 
			 	continue; 
			}

			//dont rebound off players if we're going a reasonalbe speed
			//FIXME: Players that are stunned or on the floor should still cause collisions
			if low_speed && *collider_type == ColliderType::Player{
				continue;
			}

			let target_movement = match velocity{
				Some(velocity) => velocity.as_frame_motion(translation.0, time_offset, delta),
				None => FrameMotion{ origin: translation.0, direction: Dir3::Y, distance: 0. }
			};
 
			if shape.broad_phase(&target_movement, &sphere_sweep)
				&& let Some(hit) = shape.narrow_phase( &target_movement, entity, &sphere_sweep){
				
				
			info!("Collision {}", name);
				if nearest.is_none() || hit.time < nearest.unwrap().time{
					nearest = Some(hit);
					nearest_restitution = restitution.0;
					nearest_type = *collider_type;
					target_velocity = match velocity {
						Some(velocity) => velocity.to_vec3(),
						None =>  Vec3::ZERO,
					};
				}
			}
		}
		if let Some(collision) = nearest{
			collision_count += 1;
			//collision!
			if collision_count > 1{
				info!("Collision count {}", collision_count);
			}
			let time_since_last = delta * collision.time;
			delta -= time_since_last;
			time_offset += time_since_last;

			let collision_adjustment = collision.normal * EPSILON_TOLERANCE;

			//let collision_point_shifted = collision.point + collision.normal * EPSILON_TOLERANCE;
			let bounce = {
				//if let Ok(collider_type) = collider_type_query.get(collision.entity){
					match nearest_type{
						ColliderType::Tackle(connected) => {
							if !connected{
								translation.0 = collision.point + collision_adjustment;
								ball_interaction_writer.write(BallInteractionMessage{ entity:collision.entity });
								return;
							}
							true
						}
						ColliderType::Sensor => {
							//add to sensors already hit so we dont retrigger the same one this frame
							sensors_collided.push(collision.entity);
							//translate to the snesor collision location minus a bit to get inside it and avoid a retrigger
							translation.0 = collision.point - collision_adjustment;
							pitch_sensor_writer.write(PitchSensorMessage { entity: collision.entity, location: collision.point });
							false
						}
						ColliderType::None => true,
						ColliderType::Player => true,
					}
			
			};
			if bounce{
				translation.0 = collision.point + collision_adjustment;
				let ball_v = ball_velocity.to_vec3();
				let approach_v = ball_v - target_velocity;
				let normal_vec:Vec3 = collision.normal.into();
				let approach_speed = approach_v.dot(normal_vec).min(0.);
				let next_ball_vel = ball_v - (1.0 + nearest_restitution) * approach_speed * normal_vec;
				*ball_velocity = Velocity::from_vec3(next_ball_vel).unwrap_or(Velocity::ZERO);
			}
			ball_movement = ball_velocity.as_frame_motion(translation.0, 0., delta);
		}
		else{
			translation.0 = ball_movement.final_position();
			delta = 0.;
		}
	}
	if collision_count > 0{
		commands.entity(ball_entity).remove::<ActiveControl>();
	}
	ball_velocity.direction = ball_movement.direction;
}