use super::*;

#[test]
fn a_view_command_moves_the_camera_over_time_and_at_once_when_animation_is_off() {
    let mut viewer = Viewer3d::default();
    let start = viewer.camera.get_rotation_matrix();
    viewer.camera.interpolation_mode = CameraInterpolation::Bezier;
    viewer.camera.set_t0_and_t1_current_t();
    viewer.camera.view_command_t1(View3dType::Front);
    viewer.request_start_moving_camera(DEFAULT_MOVING_SPEED);
    assert_eq!(viewer.camera.get_rotation_matrix(), start, "the view waits for the first frame");
    assert!(viewer.step_move(10.0));
    assert!(viewer.step_move(10.1));
    let midway = viewer.camera.get_rotation_matrix();
    assert!(midway != start && viewer.moving.is_some(), "a tenth of a second at speed 2 is under the half of the move");
    viewer.view(View3dType::Back);
    assert!(viewer.camera.get_rotation_matrix() == midway, "a new view command is ignored while the camera moves");
    assert!(viewer.step_move(10.6));
    assert!(viewer.moving.is_none() && !viewer.step_move(10.7), "the move ends once its time is over");
    let end = viewer.camera.get_rotation_matrix();

    let mut instant = Viewer3d::default();
    instant.cfg.camera_animation_enabled = false;
    instant.camera.interpolation_mode = CameraInterpolation::Bezier;
    instant.camera.set_t0_and_t1_current_t();
    instant.camera.view_command_t1(View3dType::Front);
    instant.request_start_moving_camera(DEFAULT_MOVING_SPEED);
    assert!(instant.moving.is_none() && instant.camera.get_rotation_matrix() == end, "without animation the view is at its target at once");

    let mut empty = Viewer3d::default();
    empty.view(View3dType::Front);
    assert!(empty.moving.is_none() && empty.camera.get_rotation_matrix() == end, "with no board built the view is at its target at once");
}


#[test]
fn issue_3_a_compass_turn_draws_each_frame_and_rebuilds_the_view_only_when_it_lands() {
    let mut s = crate::shell::State::blank();
    s.viewer3d.camera.interpolation_mode = CameraInterpolation::Bezier;
    s.viewer3d.camera.set_t0_and_t1_current_t();
    s.viewer3d.camera.view_command_t1(View3dType::Front);
    s.viewer3d.request_start_moving_camera(DEFAULT_MOVING_SPEED);
    let mut tx = rune::Tx::default();
    assert!(!s.step_3d_camera(10.0, &mut tx) && !s.step_3d_camera(10.1, &mut tx), "a frame inside the turn moves only the camera");
    assert!(s.viewer3d.moving.is_some());
    assert!(s.step_3d_camera(10.6, &mut tx) && s.viewer3d.moving.is_none(), "the landing frame rebuilds the view once");
    assert!(!s.step_3d_camera(10.7, &mut tx), "a camera at rest asks for nothing");
}

#[test]
fn a_saved_view_matrix_brings_the_camera_back_to_the_same_view() {
    let mut viewer = Viewer3d::default();
    viewer.cfg.camera_animation_enabled = false;
    viewer.camera.rotate_x(0.7);
    viewer.camera.rotate_z(-0.3);
    viewer.camera.pan([4.0, -2.0, 0.0]);
    viewer.camera.zoom(0.6);
    let saved = viewer.camera.view_matrix;
    let (zoom, position) = (viewer.camera.zoom, viewer.camera.camera_pos);
    viewer.fit_screen(true);
    viewer.view(View3dType::Back);
    assert!(viewer.camera.view_matrix != saved);
    viewer.apply_matrix(saved);
    assert_eq!(viewer.camera.view_matrix, saved);
    assert!((viewer.camera.zoom - zoom).abs() < 1e-4 * zoom, "the zoom follows the depth of the look-at point: {} against {zoom}", viewer.camera.zoom);
    for axis in 0..3 {
        assert!((viewer.camera.camera_pos[axis] - position[axis]).abs() < 1e-3, "camera position axis {axis}");
    }
    let mut too_far = saved;
    too_far[3][2] *= 1000.0;
    viewer.apply_matrix(too_far);
    assert_eq!(viewer.camera.zoom, viewer.camera.max_zoom, "a stored view beyond the zoom limit is held at the limit");
}

#[test]
#[ignore = "release: needs the stock 3D model Package_TO_SOT_THT/TO-92_Inline.step, which the stock data of the Mac does not hold"]
fn the_3d_view_lists_each_model_it_did_not_find_with_the_path_it_tried() {
    let path = Path::new(crate::test_ref::demo("pic_programmer/pic_programmer.kicad_pro"));
    let mut s = crate::shell::State::blank();
    s.install(crate::shell::open::open(path, s.look(), None).unwrap());
    let engine = s.engine.as_ref().unwrap();
    let mut found = engine.libraries().footprint("Package_TO_SOT_THT:TO-92_Inline").expect("the stock library has the footprint");
    let mut lost = found.clone();
    lost.models[0].filename = "${KIPRJMOD}/models/not-there.step".into();
    found.models.truncate(1);
    let mut board = Board::default();
    board.footprints.push(found.into());
    board.footprints.push(lost.into());
    let cache = ModelCache::new(engine.project.as_ref(), Path::new(""));
    let missing = missing_models(&board, &cache);
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].1.ends_with("not-there.step") && !missing[0].1.contains("${"), "{missing:?}");
}

#[test]
#[ignore = "release: TO-92 library footprint scene has 172 model vertices bare board zero with same body vertices"]
fn a_board_of_one_library_footprint_builds_a_scene_with_its_model() {
    let path = Path::new(crate::test_ref::demo("pic_programmer/pic_programmer.kicad_pro"));
    let mut s = crate::shell::State::blank();
    s.install(crate::shell::open::open(path, s.look(), None).unwrap());
    let engine = s.engine.as_ref().unwrap();
    let footprint = engine.libraries().footprint("Package_TO_SOT_THT:TO-92_Inline").expect("the stock library has the footprint");
    assert!(!footprint.models.is_empty(), "the footprint names a model");
    let mut board = Board::default();
    board.footprints.push(footprint.clone().into());
    let cache = Mutex::new(ModelCache::new(engine.project.as_ref(), Path::new("")));
    let built = build(std::sync::Arc::new(board), engine.project.as_ref().map(|project| project.file.clone()), Eda3dViewerSettings::default(), ColorSettings::default(), crate::theme::Colors::cold().ground.premul_srgb(1.0), &cache, Parts::default(), &AtomicU8::new(0)).expect("a board without an outline builds");
    let mut bare_board = Board::default();
    let mut bare = footprint.clone();
    bare.models.clear();
    bare_board.footprints.push(bare.into());
    let built_bare = build(std::sync::Arc::new(bare_board), engine.project.as_ref().map(|project| project.file.clone()), Eda3dViewerSettings::default(), ColorSettings::default(), crate::theme::Colors::cold().ground.premul_srgb(1.0), &cache, Parts::default(), &AtomicU8::new(0)).expect("a board without models builds");
    assert!(!built.lists.vertices.is_empty(), "the scene holds the model");
    assert_eq!(built.lists.model_vertices.len(), 172, "the TO-92 model is in the scene");
    assert_eq!(built_bare.lists.model_vertices.len(), 0, "without models the scene holds none");
    assert!(built.lists.model_vertices.len() > built_bare.lists.model_vertices.len());
    assert_eq!(built.lists.vertices.len(), built_bare.lists.vertices.len(), "the board body is the same");
}

#[test]
fn reload_board_builds_the_3d_view_again_from_the_board_in_memory_even_when_nothing_is_stale() {
    use crate::shell::{State, View, open};
    let path = std::path::Path::new(crate::test_ref::demo("pic_programmer/pic_programmer.kicad_pro"));
    let mut s = State::blank();
    s.install(open::open(path, s.look(), None).unwrap());
    s.set_view(View::Board3d);
    let wait = |s: &mut State| {
        let started = std::time::Instant::now();
        while s.viewer3d.running.is_some() {
            assert!(started.elapsed().as_secs() < 240, "the 3D view was not built in time");
            s.take_3d_build(f64::MAX);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    s.start_3d_build(false);
    wait(&mut s);
    assert!(s.viewer3d.built.is_some() && !s.viewer3d.stale);
    let first = s.viewer3d.generation;
    s.start_3d_build(false);
    assert!(s.viewer3d.running.is_none(), "a built view that is not stale starts no build");
    s.run(Action::V3dReload);
    assert!(s.viewer3d.running.is_some(), "Reload board starts a build at once");
    s.run(Action::V3dReload);
    wait(&mut s);
    assert_eq!(s.viewer3d.generation, first + 1, "a second press while the build runs starts no second build");
    assert!(s.viewer3d.built.is_some());
}

#[test]
fn a_3d_build_that_cannot_start_a_thread_shows_the_failed_state() {
    let label = "a_3d_build_that_cannot_start_a_thread_shows_the_failed_state";
    use crate::shell::{State, View, open};
    let path = std::path::Path::new(crate::test_ref::demo("pic_programmer/pic_programmer.kicad_pro"));
    let mut s = State::blank();
    s.install(open::open(path, s.look(), None).unwrap());
    s.set_view(View::Board3d);
    set_spawn_failure_for_test(true);
    s.start_3d_build(true);
    set_spawn_failure_for_test(false);
    assert_eq!(s.viewer3d.failed.as_deref(), Some("Kelvin could not start a thread for the 3D view. Close other programs and try again."), "{label}");
    assert!(s.viewer3d.running.is_none(), "{label}");
}

#[test]
fn a_selected_part_says_what_the_3d_view_shows_in_place_of_its_model() {
    use super::stage::part_note;
    assert_eq!(part_note(None, false, true), None, "a part with its model needs no note");
    assert_eq!(part_note(None, false, false).as_deref(), Some("no 3D model"));
    assert_eq!(part_note(None, true, true).as_deref(), Some("model not found"));
    assert_eq!(part_note(Some("pin header"), false, false).as_deref(), Some("no 3D model, showing a generated pin header"));
    assert_eq!(part_note(Some("relay"), true, true).as_deref(), Some("model not found, showing a generated relay"));
}
