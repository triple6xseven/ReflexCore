extends SceneTree

const Main = preload("res://main.tscn")
const Rig = preload("res://avatar_rig.gd")
var failed := false

func _initialize() -> void:
	call_deferred("_verify")

func _verify() -> void:
	var avatar = Main.instantiate()
	root.add_child(avatar)
	avatar.set_process(false)
	if avatar.rig==null:
		quit(2)
		return
	_check_cloud_turn(avatar)
	var rig = avatar.rig
	for pose in ["petted","dragged","thrown","hard_collision","landing","thinking","working","reach","sit","cloud_sit"]:
		var classic := Vector3.ZERO
		var seat: bool = pose in ["sit","cloud_sit"]
		var joint := "leftFoot" if seat else "rightHand"
		for visit in 3:
			for frame in 90:
				rig.animate(1.0/60,frame/60.0,"idle",Vector2.ZERO,Vector2.ZERO,true,true)
			for frame in 90:
				rig.animate(1.0/60,frame/60.0,pose,Vector2.ZERO,Vector2.ZERO,true,true,seat,"",pose=="cloud_sit",seat,"relaxed")
			var point: Vector3 = rig.world_bone(joint)
			if visit==0:
				classic=point
			var variant: bool = rig.alternate_seat if seat else rig.alternate
			_expect(variant==(visit==1),"Wrong rotation for "+pose)
			if visit==1:
				_expect(point.distance_to(classic)>.001,"No joint variation in "+pose)
	_check_seated_variations(rig)
	avatar.click_at=avatar.now
	for phase in ["approach","reach","grip","pull_up","settle","landing"]:
		_expect(avatar._choose_pose(phase,INF)==phase,"Click interrupted "+phase)
	_expect(avatar._choose_pose("sit",INF)=="happy","Seated click lost its reaction.")
	avatar.click_at=-5.0
	avatar.options.mode="stationary"
	avatar._process(1.0/60)
	_expect(avatar._click_pose_at(avatar.head)=="face_smile","Face touch missed.")
	_expect(avatar._click_pose_at(avatar.projected_bones.leftFoot)=="tickled","Foot touch missed.")
	avatar.motion.impact="floor"
	avatar.motion.impact_speed=420
	avatar.motion.impact_at=avatar.now
	avatar._update_contact_effect()
	_expect(avatar.contact_ring.visible and avatar.contact_ring.points.size()==25,"Landing ring missing.")
	avatar.motion.impact_at=avatar.now-1
	avatar._update_contact_effect()
	_expect(not avatar.contact_ring.visible,"Landing ring outlived its impact.")
	var expected_position := root.position
	root.position+=Vector2i(36,0)
	avatar._process(1.0/60)
	_expect(root.position==expected_position,"A stationary overlay did not recover its desktop position.")
	for tilt in [-0.74,0.74]:
		for frame in 24:
			avatar.motion.angle=tilt
			avatar._process(1.0/60)
		await RenderingServer.frame_post_draw
		var image := root.get_texture().get_image()
		var pixels := image.get_used_rect()
		_expect(pixels.has_area() and root.get_visible_rect().grow(-10).encloses(Rect2(pixels)),
			"An extreme tilt clipped the rendered model: "+str(pixels))
		_expect(root.mouse_passthrough_polygon.is_empty(),"Tilt must not clip the native Windows overlay.")

	# Pose joints can project onto transparent pixels. Select a pixel from the actual render.
	var rendered := root.get_texture().get_image()
	var center := Vector2i(rendered.get_used_rect().get_center())
	var hit := Vector2i(-1,-1)
	var distance := INF
	for y in range(rendered.get_height()):
		for x in range(rendered.get_width()):
			var pixel := Vector2i(x,y)
			var squared := Vector2(pixel-center).length_squared()
			if squared<distance and rendered.get_pixelv(pixel).a>=0.20:
				hit=pixel
				distance=squared
	_expect(hit.x>=0,"No clickable rendered pixels.")
	var rendered_point := (Vector2(hit)+Vector2(0.5,0.5))*Vector2(root.size)/Vector2(rendered.get_size())
	avatar.hit_image=rendered
	avatar.hit_image_at=avatar.now
	for previous in ["fall","climb","cloud"]:
		avatar.motion.falling=previous=="fall"
		avatar.motion.climb_progress=0.5 if previous=="climb" else 0.0
		avatar.motion.cloud_seated=previous=="cloud"
		var down := InputEventMouseButton.new()
		down.button_index=MOUSE_BUTTON_LEFT
		down.position=rendered_point
		down.pressed=true
		avatar._input(down)
		var first_token:int=avatar.gesture_token
		var moved:Vector2=avatar.press_origin+Vector2(28,0)
		avatar._maybe_grab(moved)
		_expect(avatar.motion.held and not avatar.motion.falling and avatar.motion.climb_progress==0 and not avatar.motion.cloud_seated,
			"A new drag did not interrupt "+previous)
		avatar._input(down)
		_expect(avatar.pressed and avatar.gesture_token!=first_token,
			"A fresh press did not replace the previous capture.")
		avatar._maybe_grab(avatar.press_origin+Vector2(-28,0))
		_expect(avatar.motion.held,"A fresh press did not permit another drag immediately.")
		down.pressed=false
		avatar._input(down)
		_expect(not avatar.motion.held and not avatar.pressed,"Mouse-up did not clear the current drag.")
	var right := InputEventMouseButton.new()
	right.button_index=MOUSE_BUTTON_RIGHT
	right.position=rendered_point
	right.pressed=true
	avatar.preview_until=avatar.now+5.0
	avatar._input(right)
	_expect(avatar.preview_until<=avatar.now,"Right click must cancel Dev preview.")
	_expect(avatar.menu.visible,"Right click must open the overlay menu.")
	var work: Rect2=Rect2(avatar._screen_rect(root.position+Vector2i(right.position)))
	var bounds:=Rect2(Vector2(root.position)+avatar.menu.position,avatar.menu.size)
	_expect(work.encloses(bounds),"Overlay menu crossed the monitor work area.")
	var far_corner := Vector2(-100,-100)
	avatar._track_input(far_corner,far_corner,INF)
	_expect(avatar.passthrough,"An open menu must pass through the background immediately.")
	avatar.now+=0.35
	avatar._track_input(far_corner,far_corner,INF)
	_expect(avatar.menu.visible,"The first mouse movement closed the menu before it could be reached.")
	avatar.now+=0.75
	avatar._track_input(far_corner,far_corner,INF)
	_expect(not avatar.menu.visible and avatar.passthrough,"Leaving the menu did not return control.")
	avatar.hit_image_at=avatar.now
	avatar._input(right)
	_expect(avatar.menu.visible,"The menu did not reopen after dismissing it.")
	avatar._hide_menu()
	avatar.options.clickthrough=true
	avatar.right_click_ready=true
	avatar._track_input(right.position,Vector2(root.position)+right.position,0.0)
	_expect(avatar.passthrough,"Left click-through must stay enabled over the avatar.")
	_expect(not avatar._pointer_on_character(Vector2.ZERO),"Transparent corner intercepted clicks.")
	var middle := InputEventMouseButton.new()
	middle.button_index=MOUSE_BUTTON_MIDDLE
	middle.position=right.position
	middle.pressed=true
	avatar._input(middle)
	var token: int=avatar.gesture_token
	avatar._maybe_grab(avatar.press_origin+Vector2(28,0))
	var other := InputEventMouseButton.new()
	other.button_index=MOUSE_BUTTON_LEFT
	other.position=right.position
	for down in [true,false]:
		other.pressed=down
		avatar._input(other)
	avatar._input(right)
	avatar.now+=13.0
	avatar._check_drag_release()
	_expect(avatar.pressed and avatar.motion.held and avatar.gesture_token==token,"An unrelated input or idle timeout interrupted the drag.")
	middle.pressed=false
	middle.position=Vector2(-30,-30)
	avatar._input(middle)
	_expect(not avatar.pressed and not avatar.motion.held,"Release outside the model did not end the drag.")
	avatar.hit_image_at=avatar.now
	middle.position=right.position
	middle.pressed=true
	avatar._input(middle)
	var release: String=avatar.bridge.path_join("drag-release.txt")
	if not FileAccess.file_exists(release):
		var current := str(avatar.gesture_token)
		for value in [str(avatar.gesture_token+1),current+":m",current]:
			var marker := FileAccess.open(release,FileAccess.WRITE)
			marker.store_string(value)
			marker.close()
			avatar.now+=0.2
			avatar._check_drag_release()
			_expect(avatar.pressed==(value!=current),"Only an exact host release may end the current drag.")
		DirAccess.remove_absolute(release)
	else:
		_expect(false,"Use an isolated bridge without a prior release marker.")
	avatar.hit_image_at=avatar.now
	avatar._input(right)
	avatar.menu_buttons[20].pressed.emit()
	_expect(avatar.stopping and not avatar.menu.visible,"The menu close action did not stop the overlay.")
	if not failed:
		print("Windows overlay: stable cloud turns, attentive hover hysteresis, full alpha bounds at both extreme tilts; immediate re-grab, dismissible menu, background passthrough and close action passed.")
	avatar.queue_free()
	quit(1 if failed else 0)

func _check_seated_variations(rig: RefCounted) -> void:
	const FRAME := 1.0/60
	_expect(Rig.CLOUD_SEQUENCE.count(Rig.CloudPose.TUCK)*6<=Rig.CLOUD_SEQUENCE.size(),
		"Knee tucks must occupy at most half the previous share of cloud poses")
	for cloudy in [false,true]:
		rig.animate(FRAME,0,"idle",Vector2.ZERO,Vector2.ZERO,true,true)
		var sides: Array[float] = []
		var crossing := false
		var tucked := false
		var hugs := 0
		# Standalone preview shows both leg orders before the tucked variation.
		for tick in 1500:
			rig.animate(FRAME,tick*FRAME,"cloud_sit" if cloudy else "sit",Vector2.ZERO,Vector2.ZERO,true,true,true,"",cloudy,true,"relaxed",1.0,false,true)
			if rig.crossed>.99 and not crossing:
				sides.append(rig.cross_direction)
				var left: Vector3 = rig.world_bone("leftLowerLeg")
				var right: Vector3 = rig.world_bone("rightLowerLeg")
				_expect(signf(left.y-right.y)==rig.cross_direction,"Raised knee must match the crossed side")
			crossing=rig.crossed>.99
			if rig.hug_progress>.9 and not tucked:
				hugs+=1
			tucked=rig.hug_progress>.9
		_expect(sides.size()==2 and sides[0]==-sides[1],"Seated leg crossings must alternate legs")
		_expect(hugs==(1 if cloudy else 0),"Only the cloud preview should briefly tuck the knees")
		rig.animate(FRAME,30,"sit",Vector2.ZERO,Vector2.ZERO,true,true,true,"",cloudy,true,"still")
		_expect(rig.crossed==0.0,"Still must suppress crossing")

func _check_cloud_turn(avatar: Node) -> void:
	avatar.pivot.rotation.y=-.77
	avatar.cloud_turn_target=-.77
	for direction in [1.0,-1.0]:
		for tick in 100:
			var before: float=avatar.pivot.rotation.y
			avatar._update_facing(1.0/60,true,direction*240,0)
			var step: float=(avatar.pivot.rotation.y-before)*direction
			_expect(step>=-.00001 and step<.063,"Discontinuous cloud turn")
		_expect(absf(avatar.pivot.rotation.y-direction*.77)<.006,"Failed to face cursor")
		# A transient sample or animated body overlap must not reverse the seat.
		for tick in 60:
			var offset: float=-direction*(240.0 if tick%3==0 else 12.0)
			avatar._update_facing(1.0/60,true,offset,0)
		_expect(absf(avatar.pivot.rotation.y-direction*.77)<.006,"Cloud reacted to a brief cursor crossing")
		for tick in 24:
			avatar._update_facing(1.0/60,true,-direction*240,0,false)
		_expect(avatar.cloud_look_side==direction,"Cloud changed sides in transit")
	if avatar.rig.refined:
		_expect(avatar._choose_pose("cloud_sit",20)=="attentive","Failed to notice the cursor")
		for distance in [33.0,41.0,50.0,32.0]:
			_expect(avatar._choose_pose("cloud_sit",distance)=="attentive","Attentive pose flickered")
		_expect(avatar._choose_pose("cloud_sit",55)=="cloud_sit","Attentive pose stayed latched")
	avatar._update_facing(1.0/60,false,240,0)
	_expect(not avatar.cloud_turning,"Cloud turn leaked into another state")

func _expect(ok: bool, message: String) -> void:
	if not ok:
		failed=true
		push_error(message)
